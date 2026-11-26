use crate::decision::{BlockedCard, CastBlock, PriorityAction};
use crate::game::Game;
use crate::object::{GroupId, ObjectKind};
use crate::turn::Step;
use mtg_ir::Ability;
use mtg_ir::CardFace;
use mtg_ir::cost::Cost;
use mtg_ir::obj_ref::{CounterKind, Value};

impl Game {
    /// Why playing a land is not legal now, or None when it is (rule 305.1).
    fn land_play_blocker(&self, seat: usize) -> Option<CastBlock> {
        let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
        if !(main_phase && seat == self.active_player && self.stack.runs.is_empty()) {
            Some(CastBlock::WrongTiming)
        } else if self.lands_played_this_turn >= 1 {
            Some(CastBlock::LandAlreadyPlayed)
        } else {
            None
        }
    }

    /// Why casting this spell face from the hand is not legal now, or None when it is
    /// (rule 601.2). The checks run in the order of `CastBlock`, so the reason is the first
    /// thing that stands in the way.
    #[allow(clippy::too_many_arguments)]
    fn spell_face_blocker(
        &self,
        seat: usize,
        group_id: GroupId,
        card_id: &str,
        face: &CardFace,
        main_phase: bool,
        is_active: bool,
        stack_empty: bool,
    ) -> Option<CastBlock> {
        // Timing check
        let is_instant_speed = face.is_instant() || face.has_flash();
        if !(is_instant_speed || (main_phase && is_active && stack_empty)) {
            return Some(CastBlock::WrongTiming);
        }

        let can_afford_base = face.mana_cost.as_ref().is_some_and(|cost| {
            let total_cost = self.compute_spell_cost(seat, cost, Some(card_id), 0, None);
            self.can_afford(seat, &total_cost)
        });
        let can_afford_alt = face.alternative_costs.iter().any(|c| match c {
            Cost::Mana(mc) => {
                let total_cost = self.compute_spell_cost(seat, mc, Some(card_id), 0, None);
                self.can_afford(seat, &total_cost)
            }
            _ => false,
        });
        if !can_afford_base && !can_afford_alt {
            return Some(CastBlock::NotEnoughMana);
        }

        // A modal spell needs enough modes with legal targets (rule 700.2a)
        if let Some(modes) = face.modal_modes()
            && self.legal_mode_indices(seat, modes).len() < modes.min_max().0
        {
            return Some(CastBlock::NoLegalModes);
        }

        // Target check: each target must have >= 1 legal choice
        let targets = if face.modal_modes().is_some() {
            Vec::new()
        } else {
            face.spell_targets_owned()
        };
        if !self.targets_choosable(seat, None, &targets) {
            return Some(CastBlock::NoLegalTargets);
        }

        // Additional costs check
        for cost in &face.additional_costs {
            if let Cost::Sacrifice { filter, count } = cost
                && !self.can_pay_sacrifice(seat, group_id, filter, count)
            {
                return Some(CastBlock::CannotPayCost);
            }
        }
        None
    }

    /// The cards in the hand that `actions` does not let the seat play or cast, each with the
    /// reason, so a client can say why instead of guessing. A card whose faces fail for
    /// different reasons gets the reason of the face that came closest to legal.
    pub fn blocked_hand_cards(&self, seat: usize, actions: &[PriorityAction]) -> Vec<BlockedCard> {
        let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
        let is_active = seat == self.active_player;
        let stack_empty = self.stack.runs.is_empty();
        let mut blocked = Vec::new();
        for group in &self.players[seat].hand.groups {
            let usable = actions.iter().any(|a| match a {
                PriorityAction::PlayLand { group_id } | PriorityAction::CastSpell { group_id } => {
                    *group_id == group.id
                }
                PriorityAction::ActivateAbility { .. } => false,
            });
            if usable {
                continue;
            }
            let ObjectKind::Card(ref card_id) = group.state.kind else {
                continue;
            };
            let Some(def) = self.catalog.get(card_id) else {
                continue;
            };
            let faces: Vec<&CardFace> = if def.faces.is_empty() {
                vec![&def.face]
            } else {
                def.faces.iter().collect()
            };
            let reason = faces
                .iter()
                .filter_map(|face| {
                    if face.is_land() {
                        self.land_play_blocker(seat)
                    } else {
                        self.spell_face_blocker(
                            seat,
                            group.id,
                            card_id,
                            face,
                            main_phase,
                            is_active,
                            stack_empty,
                        )
                    }
                })
                .max();
            if let Some(reason) = reason {
                blocked.push(BlockedCard {
                    group_id: group.id,
                    reason,
                });
            }
        }
        blocked
    }

    pub fn legal_priority_actions(&self, seat: usize) -> Vec<PriorityAction> {
        let mut actions = Vec::new();

        let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
        let is_active = seat == self.active_player;
        let stack_empty = self.stack.runs.is_empty();

        // 1. Play Land (rule 305.1)
        if self.land_play_blocker(seat).is_none() {
            for group in &self.players[seat].hand.groups {
                if let ObjectKind::Card(ref card_id) = group.state.kind
                    && let Some(def) = self.catalog.get(card_id)
                {
                    let can_play_land = def.is_land() || def.faces.iter().any(|f| f.is_land());
                    if can_play_land {
                        actions.push(PriorityAction::PlayLand { group_id: group.id });
                    }
                }
            }
        }

        // 2. Cast Spell (rule 601.2)
        for group in &self.players[seat].hand.groups {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.get(card_id)
            {
                let faces_to_check: Vec<&CardFace> = if def.faces.is_empty() {
                    vec![&def.face]
                } else {
                    def.faces.iter().collect()
                };

                let mut can_cast_any = false;
                for face in faces_to_check {
                    if face.is_land() {
                        continue;
                    }
                    if self
                        .spell_face_blocker(
                            seat,
                            group.id,
                            card_id,
                            face,
                            main_phase,
                            is_active,
                            stack_empty,
                        )
                        .is_none()
                    {
                        can_cast_any = true;
                        break;
                    }
                }

                if can_cast_any {
                    actions.push(PriorityAction::CastSpell { group_id: group.id });
                }
            }
        }

        // 2b. Adventure creature face from exile (rule 715.3d)
        for group in &self.exile.groups {
            if group.state.owner.0 == seat
                && group.state.on_an_adventure
                && let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.get(card_id)
                && def.layout == mtg_ir::CardLayout::Adventure
            {
                let creature_face = def.faces.first().unwrap_or(&def.face);
                if let Some(ref cost) = creature_face.mana_cost {
                    let total_cost = self.compute_spell_cost(seat, cost, Some(card_id), 0, None);
                    let is_instant_speed = creature_face.is_instant() || creature_face.has_flash();
                    let timing_ok = is_instant_speed || (main_phase && is_active && stack_empty);
                    if timing_ok && self.can_afford(seat, &total_cost) {
                        actions.push(PriorityAction::CastSpell { group_id: group.id });
                    }
                }
            }
        }

        // Flashback from graveyard (rule 702.34)
        for group in &self.players[seat].graveyard.runs {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.get(card_id)
            {
                if def.is_land() {
                    continue;
                }
                let fb_cost = def.face.alternative_costs.iter().find_map(|c| match c {
                    Cost::Flashback(mc) => Some(mc),
                    _ => None,
                });
                let Some(fb_cost) = fb_cost else {
                    continue;
                };
                let total_cost = self.compute_spell_cost(seat, fb_cost, Some(card_id), 0, None);
                if !self.can_afford(seat, &total_cost) {
                    continue;
                }
                let is_instant_speed = def.is_instant() || def.has_flash();
                let timing_ok = is_instant_speed || (main_phase && is_active && stack_empty);
                if !timing_ok {
                    continue;
                }
                let targets = def.face.spell_targets_owned();
                if !self.targets_choosable(seat, None, &targets) {
                    continue;
                }
                // Flashback keeps the additional costs of the spell (rule 702.34a).
                let add_costs_ok = def.face.additional_costs.iter().all(|cost| match cost {
                    Cost::Sacrifice { filter, count } => {
                        self.can_pay_sacrifice(seat, group.id, filter, count)
                    }
                    _ => true,
                });
                if !add_costs_ok {
                    continue;
                }
                actions.push(PriorityAction::CastSpell { group_id: group.id });
            }
        }

        // 3. Activate non-mana ability (rule 602, 606)
        for group in &self.battlefield.groups {
            if self.effective_controller(group) != seat {
                continue;
            }
            let Some(def) = self.get_card_def(&group.state.kind) else {
                continue;
            };
            for (idx, ab) in def.active_face(&group.state).abilities.iter().enumerate() {
                let Ability::Activated {
                    costs,
                    effects,
                    is_mana_ability,
                    restrictions,
                } = ab
                else {
                    continue;
                };

                // A loyalty ability is never a mana ability, whatever it produces (rule 605.1a).
                let is_loyalty = costs.iter().any(|c| matches!(c, Cost::Loyalty(_)));
                if *is_mana_ability && !is_loyalty {
                    continue;
                }

                // Restriction checks
                let sorcery_speed = is_loyalty
                    || restrictions.contains(&mtg_ir::ability::ActivationRestriction::SorcerySpeed);
                if sorcery_speed && !(main_phase && is_active && stack_empty) {
                    continue;
                }
                if restrictions.contains(&mtg_ir::ability::ActivationRestriction::OncePerTurn)
                    && group
                        .state
                        .activations_this_turn
                        .get(&idx)
                        .copied()
                        .unwrap_or(0)
                        > 0
                {
                    continue;
                }
                if is_loyalty && group.state.loyalty_activated_this_turn {
                    continue;
                }

                // Cost checks
                let mut can_pay = true;
                for cost in costs {
                    match cost {
                        Cost::Tap => {
                            if !self.can_pay_tap_cost(group) {
                                can_pay = false;
                                break;
                            }
                        }
                        Cost::Loyalty(delta) => {
                            if *delta < 0 {
                                let cur = group
                                    .state
                                    .counters
                                    .get(&CounterKind::Loyalty)
                                    .and_then(|q| q.to_i64())
                                    .unwrap_or(0);
                                if cur < -*delta {
                                    can_pay = false;
                                    break;
                                }
                            }
                        }
                        Cost::SacrificeSelf => {}
                        Cost::Sacrifice { filter, count } => {
                            if !self.can_pay_sacrifice(seat, group.id, filter, count) {
                                can_pay = false;
                                break;
                            }
                        }
                        Cost::PayLife(val) => {
                            if let Value::Fixed(q) = val
                                && self.players[seat].life < *q
                            {
                                can_pay = false;
                                break;
                            }
                        }
                        Cost::Mana(mc) => {
                            let uses_source = costs
                                .iter()
                                .any(|c| matches!(c, Cost::Tap | Cost::SacrificeSelf));
                            let affordable = if uses_source {
                                self.can_afford_without(seat, mc, group.id)
                            } else {
                                self.can_afford(seat, mc)
                            };
                            if !affordable {
                                can_pay = false;
                                break;
                            }
                        }
                        Cost::Crew(power) => {
                            // A Vehicle can't crew itself (rule 702.122a).
                            let total_power = self.crew_options(seat, group.id).iter().fold(
                                0i64,
                                |acc, (_, q, p)| {
                                    acc.saturating_add(
                                        q.to_i64()
                                            .unwrap_or(i64::MAX)
                                            .saturating_mul(i64::from(*p)),
                                    )
                                },
                            );
                            if total_power < i64::from(*power) {
                                can_pay = false;
                                break;
                            }
                        }
                        Cost::DiscardCard(val) => {
                            let req = match val {
                                Value::Fixed(q) => q.to_i64().unwrap_or(0).max(0) as usize,
                                _ => 1,
                            };
                            let hand_count = self.players[seat]
                                .hand
                                .groups
                                .iter()
                                .map(|g| g.qty.to_i64().unwrap_or(1).max(1) as usize)
                                .sum::<usize>();
                            if hand_count < req {
                                can_pay = false;
                                break;
                            }
                        }
                        Cost::Kicker(mc) => {
                            if !self.can_afford(seat, mc) {
                                can_pay = false;
                                break;
                            }
                        }
                        Cost::Flashback(_) => {
                            can_pay = false;
                            break;
                        }
                    }
                }
                if !can_pay {
                    continue;
                }

                // Target checks
                let specs: Vec<_> = effects
                    .iter()
                    .filter_map(|eff| eff.target_spec().cloned())
                    .collect();
                if !self.targets_choosable(seat, Some(group.id), &specs) {
                    continue;
                }

                actions.push(PriorityAction::ActivateAbility {
                    group_id: group.id,
                    ability_index: idx,
                    qty: group.qty.clone(),
                    is_mana_ability: false,
                });
            }
        }

        // 4. Activate mana ability (rule 605)
        actions.extend(self.mana_ability_actions(seat));

        actions
    }

    /// The mana abilities the player can activate now (rule 605), also while paying a cost.
    pub fn mana_ability_actions(&self, seat: usize) -> Vec<PriorityAction> {
        let mut actions = Vec::new();
        for group in &self.battlefield.groups {
            if self.effective_controller(group) == seat
                && let Some(def) = self.get_card_def(&group.state.kind)
            {
                for (idx, ab) in def.active_face(&group.state).abilities.iter().enumerate() {
                    if let Ability::Activated {
                        costs,
                        is_mana_ability: true,
                        ..
                    } = ab
                    {
                        let mut can_pay = true;
                        for cost in costs {
                            match cost {
                                Cost::Tap => {
                                    if !self.can_pay_tap_cost(group) {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::SacrificeSelf => {}
                                Cost::Sacrifice { filter, count } => {
                                    if !self.can_pay_sacrifice(seat, group.id, filter, count) {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::PayLife(val) => {
                                    if let Value::Fixed(q) = val
                                        && self.players[seat].life < *q
                                    {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::Mana(mc) => {
                                    if !self.players[seat].mana_pool.can_pay(mc) {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::Loyalty(_)
                                | Cost::Crew(_)
                                | Cost::DiscardCard(_)
                                | Cost::Kicker(_)
                                | Cost::Flashback(_) => {
                                    can_pay = false;
                                    break;
                                }
                            }
                        }

                        if can_pay {
                            actions.push(PriorityAction::ActivateAbility {
                                group_id: group.id,
                                ability_index: idx,
                                qty: group.qty.clone(),
                                is_mana_ability: true,
                            });
                        }
                    }
                }
            }
        }

        actions
    }
}
