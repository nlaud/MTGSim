use crate::decision::PriorityAction;
use crate::game::Game;
use crate::object::ObjectKind;
use crate::turn::Step;
use mtg_ir::Ability;
use mtg_ir::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::obj_ref::{CounterKind, Value};

impl Game {
    pub fn legal_priority_actions(&self, seat: usize) -> Vec<PriorityAction> {
        let mut actions = Vec::new();

        let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
        let is_active = seat == self.active_player;
        let stack_empty = self.stack.runs.is_empty();

        // 1. Play Land (rule 305.1)
        if main_phase && is_active && stack_empty && self.lands_played_this_turn < 1 {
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
                    let can_afford_base = face.mana_cost.as_ref().is_some_and(|cost| {
                        let total_cost =
                            self.compute_spell_cost(seat, cost, Some(card_id), 0, None);
                        self.can_afford(seat, &total_cost)
                    });
                    let can_afford_alt = face.alternative_costs.iter().any(|c| match c {
                        Cost::Mana(mc) => {
                            let total_cost =
                                self.compute_spell_cost(seat, mc, Some(card_id), 0, None);
                            self.can_afford(seat, &total_cost)
                        }
                        _ => false,
                    });
                    if !can_afford_base && !can_afford_alt {
                        continue;
                    }
                    // Timing check
                    let is_instant_speed = face.is_instant() || face.has_flash();
                    let timing_ok = is_instant_speed || (main_phase && is_active && stack_empty);
                    if !timing_ok {
                        continue;
                    }

                    // A modal spell needs enough modes with legal targets (rule 700.2a)
                    if let Some(modes) = face.modal_modes()
                        && self.legal_mode_indices(seat, modes).len() < modes.min_max().0
                    {
                        continue;
                    }

                    // Target check: each target must have >= 1 legal choice
                    let targets = if face.modal_modes().is_some() {
                        Vec::new()
                    } else {
                        face.spell_targets_owned()
                    };
                    let mut targets_ok = true;
                    for spec in &targets {
                        if self.get_legal_target_choices(seat, &spec.filter).is_empty() {
                            targets_ok = false;
                            break;
                        }
                    }
                    if !targets_ok {
                        continue;
                    }

                    // Additional costs check
                    let mut add_costs_ok = true;
                    for cost in &face.additional_costs {
                        if let Cost::Sacrifice { filter, .. } = cost {
                            let has_sac = self.battlefield.groups.iter().any(|g| {
                                self.effective_controller(g) == seat
                                    && self.matches_filter_static(g, filter, seat)
                            });
                            if !has_sac {
                                add_costs_ok = false;
                                break;
                            }
                        }
                    }
                    if !add_costs_ok {
                        continue;
                    }

                    can_cast_any = true;
                    break;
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
                let mut targets_ok = true;
                for spec in &targets {
                    if self.get_legal_target_choices(seat, &spec.filter).is_empty() {
                        targets_ok = false;
                        break;
                    }
                }
                if !targets_ok {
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
                        Cost::Sacrifice { filter, .. } => {
                            let has_match = self.battlefield.groups.iter().any(|g| {
                                g.state.controller.0 == seat
                                    && self.matches_filter_static(g, filter, seat)
                            });
                            if !has_match {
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
                            if !self.can_afford(seat, mc) {
                                can_pay = false;
                                break;
                            }
                        }
                        Cost::Crew(power) => {
                            let mut total_power = 0;
                            for g in &self.battlefield.groups {
                                if self.effective_controller(g) == seat && !g.state.tapped {
                                    let chars = self.compute_characteristics(g);
                                    if chars.card_types.contains(&CardType::Creature) {
                                        if let Some(p) = chars.power {
                                            if p > 0 {
                                                let qty_i =
                                                    g.qty.to_i64().unwrap_or(1).max(1) as i32;
                                                total_power += p * qty_i;
                                            }
                                        }
                                    }
                                }
                            }
                            if total_power < *power as i32 {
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
                let mut targets_ok = true;
                for eff in effects {
                    if let Some(spec) = eff.target_spec()
                        && self
                            .get_legal_target_choices_from(seat, &spec.filter, Some(group.id))
                            .is_empty()
                    {
                        targets_ok = false;
                        break;
                    }
                }
                if !targets_ok {
                    continue;
                }

                actions.push(PriorityAction::ActivateAbility {
                    group_id: group.id,
                    ability_index: idx,
                    qty: group.qty.clone(),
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
                                Cost::Sacrifice { filter, .. } => {
                                    let has_match = self.battlefield.groups.iter().any(|g| {
                                        g.state.controller.0 == seat
                                            && self.matches_filter_static(g, filter, seat)
                                    });
                                    if !has_match {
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
                            });
                        }
                    }
                }
            }
        }

        actions
    }
}
