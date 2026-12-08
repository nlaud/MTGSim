use crate::decision::{BlockedCard, CastBlock, PriorityAction};
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{Game, GameStage};
use crate::object::{GroupId, ObjectKind, PlayerId};
use crate::turn::Step;
use mtg_ir::Ability;
use mtg_ir::CardFace;
use mtg_ir::cost::Cost;
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::{CounterKind, Value};

/// A card outside the hand that a seat has a way to cast: the face it is cast as, and the mana
/// costs it may be cast for.
struct OutsideHandCast {
    group_id: GroupId,
    card_id: String,
    face: CardFace,
    costs: Vec<ManaCost>,
}

impl Game {
    /// Whether the seat controls a legendary creature or a legendary planeswalker (rule 205.4e).
    fn controls_legendary_creature_or_walker(&self, seat: usize) -> bool {
        self.battlefield.groups.iter().any(|g| {
            g.state.controller.0 == seat && {
                let chars = self.compute_characteristics(g);
                chars
                    .supertypes
                    .contains(&mtg_ir::card_type::SuperType::Legendary)
                    && (chars
                        .card_types
                        .contains(&mtg_ir::card_type::CardType::Creature)
                        || chars
                            .card_types
                            .contains(&mtg_ir::card_type::CardType::Planeswalker))
            }
        })
    }

    /// Why playing a land is not legal now, or None when it is (rule 305.1).
    fn land_play_blocker(&self, seat: usize) -> Option<CastBlock> {
        let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
        if !(main_phase && seat == self.active_player && self.stack.runs.is_empty()) {
            Some(CastBlock::WrongTiming)
        } else if self.lands_played_this_turn >= self.land_plays_allowed(seat) {
            Some(CastBlock::LandAlreadyPlayed)
        } else {
            None
        }
    }

    /// Why casting this spell face from the hand is not legal now, or None when it is
    /// (rule 601.2). The checks run in the order of `CastBlock`, so the reason is the first
    /// thing that stands in the way.
    fn spell_face_blocker(
        &self,
        seat: usize,
        group_id: GroupId,
        card_id: &str,
        face: &CardFace,
    ) -> Option<CastBlock> {
        let costs = self.face_cast_costs(seat, face);
        self.spell_blocker(seat, group_id, card_id, face, &costs)
    }

    /// The mana costs a spell face may be cast for from a zone that lets the seat cast it: its
    /// printed cost and its alternative costs (rule 118.9).
    fn face_cast_costs(&self, seat: usize, face: &CardFace) -> Vec<ManaCost> {
        let mut costs: Vec<ManaCost> = face
            .mana_cost
            .iter()
            .chain(face.alternative_costs.iter().filter_map(|c| match c {
                Cost::Mana(mc) => Some(mc),
                _ => None,
            }))
            .cloned()
            .collect();
        // A morph, megamorph or disguise card may be cast face down for {3} (rule 708.4).
        if face
            .alternative_costs
            .iter()
            .any(|c| matches!(c, Cost::Morph(_) | Cost::Megamorph(_) | Cost::Disguise(_)))
        {
            costs.push(crate::facedown::face_down_cast_cost());
        }
        // A creature card with mutate may be cast for its mutate cost when a creature can be
        // its target (rule 702.140a). Only such a card pays for the search for one.
        let mutate: Vec<ManaCost> = face
            .alternative_costs
            .iter()
            .filter_map(|c| match c {
                Cost::Mutate(mc) => Some(mc.clone()),
                _ => None,
            })
            .collect();
        if !mutate.is_empty()
            && face
                .card_types
                .contains(&mtg_ir::card_type::CardType::Creature)
            && !self
                .get_legal_target_choices(seat, &Self::mutate_target_spec(seat).filter)
                .is_empty()
        {
            costs.extend(mutate);
        }
        costs
    }

    /// Why casting this spell face for one of `costs` is not legal now, or None when it is
    /// (rule 601.2). The checks run in the order of `CastBlock`, so the reason is the first
    /// thing that stands in the way.
    fn spell_blocker(
        &self,
        seat: usize,
        group_id: GroupId,
        card_id: &str,
        face: &CardFace,
        costs: &[ManaCost],
    ) -> Option<CastBlock> {
        // A prohibition on casting (rule 601.3), and permission to cast as though with flash
        // (rule 601.3b).
        let (prohibited, flash_allowed) = self.cast_permissions(seat, card_id, face);
        if prohibited {
            return Some(CastBlock::Prohibited);
        }
        // Timing check
        let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
        let sorcery_timing = main_phase && seat == self.active_player && self.stack.runs.is_empty();
        let is_instant_speed = face.is_instant() || face.has_flash() || flash_allowed;
        if !(is_instant_speed || sorcery_timing) {
            return Some(CastBlock::WrongTiming);
        }
        for ability in &face.abilities {
            if let mtg_ir::Ability::CastOnlyAtCombatTiming(timing) = ability
                && !self.combat_timing_allows(timing)
            {
                return Some(CastBlock::WrongTiming);
            }
            if let mtg_ir::Ability::CastOnlyAfterUpkeep { opponents_turn } = ability
                && (!self.is_after_upkeep() || (*opponents_turn && seat == self.active_player))
            {
                return Some(CastBlock::WrongTiming);
            }
        }

        // A legendary instant or sorcery can only be cast by a player who controls a
        // legendary creature or a legendary planeswalker (rule 205.4e).
        if face
            .supertypes
            .contains(&mtg_ir::card_type::SuperType::Legendary)
            && (face.is_instant() || face.is_sorcery())
            && !self.controls_legendary_creature_or_walker(seat)
        {
            return Some(CastBlock::NeedsLegend);
        }

        let can_afford = costs.iter().any(|cost| {
            let total_cost = self.compute_spell_cost(seat, cost, Some(card_id), 0, None);
            self.can_afford_spell(seat, &total_cost, Some(card_id))
        });
        if !can_afford {
            return Some(CastBlock::NotEnoughMana);
        }

        // A modal spell needs enough modes with legal targets (rule 700.2a)
        if let Some(modes) = face.modal_modes()
            && !modes.allow_repeat
            && self.legal_mode_indices(seat, modes).len() < modes.min_max().0
        {
            return Some(CastBlock::NoLegalModes);
        }
        if let Some(modes) = face.modal_modes()
            && modes.allow_repeat
            && self.legal_mode_indices(seat, modes).is_empty()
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
            if let Cost::PayLife(Value::Fixed(q)) = cost
                && !self.can_pay_life(seat, q)
            {
                return Some(CastBlock::CannotPayCost);
            }
        }
        None
    }

    /// The cards outside the hand that a seat has a way to cast (rule 601.2a): a card with
    /// flashback in its graveyard (rule 702.34a), and an Adventure card it owns that is on an
    /// adventure in exile, as its creature (rule 715.3d). Each comes with the face it is cast
    /// as and the mana costs it may be cast for.
    fn castable_outside_hand(&self, seat: usize) -> Vec<OutsideHandCast> {
        let mut cards = Vec::new();
        for group in &self.exile.groups {
            if group.state.owner.0 == seat
                && group.state.on_an_adventure
                && let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
                && def.layout == mtg_ir::CardLayout::Adventure
            {
                let face = def.faces.first().unwrap_or(&def.face).clone();
                cards.push(OutsideHandCast {
                    group_id: group.id,
                    card_id: card_id.clone(),
                    costs: face.mana_cost.iter().cloned().collect(),
                    face,
                });
            }
        }
        // A card in exile that an effect lets this seat cast (rules 400.7h and 406.3a): a card
        // that was exiled face down is cast for the cost of the card it is.
        for group in &self.exile.groups {
            if group.state.may_cast_by == Some(seat)
                && let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.get(card_id)
                && !def.is_land()
                && let Some(cost) = def.face.mana_cost.as_ref()
            {
                cards.push(OutsideHandCast {
                    group_id: group.id,
                    card_id: card_id.clone(),
                    face: def.face.clone(),
                    costs: vec![cost.clone()],
                });
            }
        }
        // A face-down card the seat exiled and may look at, when an effect lets it cast spells
        // like it from among those cards (rule 601.3f).
        for group in &self.exile.groups {
            if group.state.face_down
                && group.state.face_down_viewer == Some(PlayerId(seat))
                && let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.get(card_id)
                && !def.is_land()
                && let Some(cost) = def.face.mana_cost.as_ref()
                && self.may_cast_from_face_down_exile(seat, card_id, &def.face)
            {
                cards.push(OutsideHandCast {
                    group_id: group.id,
                    card_id: card_id.clone(),
                    face: def.face.clone(),
                    costs: vec![cost.clone()],
                });
            }
        }
        // The copy of a prepare spell waits in exile while its permanent is prepared
        // (rule 723.3c).
        for group in &self.exile.groups {
            if group.state.owner.0 == seat
                && group.state.prepare_copy
                && let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.get(card_id)
                && let Some(spell) = def.faces.get(1)
            {
                cards.push(OutsideHandCast {
                    group_id: group.id,
                    card_id: card_id.clone(),
                    costs: spell.mana_cost.iter().cloned().collect(),
                    face: spell.clone(),
                });
            }
        }
        // A commander in the command zone, for its mana cost plus its tax (rule 903.8).
        for group in &self.command.groups {
            if group.state.owner.0 == seat
                && let Some(commander) = group.state.commander
                && let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
                && !def.is_land()
                && let Some(cost) = def.face.mana_cost.as_ref()
            {
                let tax = ManaCost {
                    generic: self.commander_tax(commander),
                    ..ManaCost::default()
                };
                cards.push(OutsideHandCast {
                    group_id: group.id,
                    card_id: card_id.clone(),
                    face: def.face.clone(),
                    costs: vec![cost.add(&tax)],
                });
            }
        }
        // The top card of the library, when an effect lets the seat cast spells from there
        // (rule 401.5).
        if let Some(group) = self.players[seat].library.runs.first()
            && self.has_library_top_ability(
                seat,
                &mtg_ir::continuous::ContinuousModification::MayCastFromLibraryTop,
            )
            && let ObjectKind::Card(ref card_id) = group.state.kind
            && let Some(def) = self.catalog.get(card_id)
            && !def.is_land()
            && let Some(cost) = def.face.mana_cost.as_ref()
        {
            cards.push(OutsideHandCast {
                group_id: group.id,
                card_id: card_id.clone(),
                face: def.face.clone(),
                costs: vec![cost.clone()],
            });
        }
        // A card in the graveyard an effect lets the seat cast, for its mana cost (rule 400.7g).
        for group in &self.players[seat].graveyard.runs {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.get(card_id)
                && !def.is_land()
                && let Some(cost) = def.face.mana_cost.as_ref()
                && self.may_use_from_graveyard(seat, &def)
                && !def
                    .face
                    .alternative_costs
                    .iter()
                    .any(|c| matches!(c, Cost::Flashback(_)))
            {
                cards.push(OutsideHandCast {
                    group_id: group.id,
                    card_id: card_id.clone(),
                    face: def.face.clone(),
                    costs: vec![cost.clone()],
                });
            }
        }
        // A card that says it may be cast from the graveyard (rule 113.6f).
        for group in &self.players[seat].graveyard.runs {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
                && !def.is_land()
                && let Some(cost) = def.face.mana_cost.as_ref()
                && def.face.abilities.iter().any(|a| match a {
                    Ability::Static(sa) => {
                        sa.modifications.iter().any(|m| {
                            matches!(
                                m,
                                mtg_ir::continuous::ContinuousModification::CastableFromGraveyard
                            )
                        }) && sa
                            .condition
                            .as_ref()
                            .is_none_or(|c| self.eval_condition(c, seat))
                    }
                    _ => false,
                })
            {
                cards.push(OutsideHandCast {
                    group_id: group.id,
                    card_id: card_id.clone(),
                    face: def.face.clone(),
                    costs: vec![cost.clone()],
                });
            }
        }
        for group in &self.players[seat].graveyard.runs {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
                && !def.is_land()
                && let Some(flashback) = def.face.alternative_costs.iter().find_map(|c| match c {
                    Cost::Flashback(mc) => Some(mc.clone()),
                    _ => None,
                })
            {
                cards.push(OutsideHandCast {
                    group_id: group.id,
                    card_id: card_id.clone(),
                    face: def.face.clone(),
                    costs: vec![flashback],
                });
            }
        }
        // A card an effect lets the seat cast from its graveyard (rule 611.3d). A card with
        // flashback is listed above.
        for group in &self.players[seat].graveyard.runs {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.get(card_id)
                && !def.is_land()
                && !cards.iter().any(|c| c.group_id == group.id)
                && def.face.mana_cost.is_some()
                && self
                    .graveyard_cast_gains(seat, card_id, &def.face)
                    .is_some()
            {
                cards.push(OutsideHandCast {
                    group_id: group.id,
                    card_id: card_id.clone(),
                    face: def.face.clone(),
                    costs: self.face_cast_costs(seat, &def.face),
                });
            }
        }
        cards
    }

    /// The groups of the cards outside the hand that a seat has a way to cast, whether it can
    /// cast them now or not, so a client can show them with the hand.
    pub fn castable_outside_hand_ids(&self, seat: usize) -> Vec<GroupId> {
        let mut ids: Vec<GroupId> = self
            .castable_outside_hand(seat)
            .into_iter()
            .map(|c| c.group_id)
            .collect();
        // A land card in the graveyard that an effect lets the seat play (rule 400.7i).
        for group in &self.players[seat].graveyard.runs {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.get(card_id)
                && def.is_land()
                && self.may_use_from_graveyard(seat, &def)
            {
                ids.push(group.id);
            }
        }
        // The companion waits outside the game to be taken (rule 116.2g).
        ids.extend(self.waiting_companion(seat));
        // A card in the graveyard whose ability works from there (rule 113.6j).
        for action in self.graveyard_activation_actions(seat) {
            if let PriorityAction::ActivateAbility { group_id, .. } = action
                && !ids.contains(&group_id)
            {
                ids.push(group_id);
            }
        }
        ids
    }

    /// The cards in the hand, and the cards outside it the seat has a way to cast, that
    /// `actions` does not let the seat play or cast, each with the reason, so a client can say
    /// why instead of guessing. A card whose faces fail for different reasons gets the reason
    /// of the face that came closest to legal.
    pub fn blocked_cards(&self, seat: usize, actions: &[PriorityAction]) -> Vec<BlockedCard> {
        let usable = |id: GroupId| {
            actions.iter().any(|a| match a {
                PriorityAction::PlayLand { group_id }
                | PriorityAction::CastSpell { group_id }
                | PriorityAction::TakeCompanion { group_id }
                | PriorityAction::Special { group_id, .. } => *group_id == id,
                PriorityAction::ActivateAbility { .. } => false,
            })
        };
        let mut blocked = Vec::new();
        for group in &self.players[seat].hand.groups {
            if usable(group.id) {
                continue;
            }
            let ObjectKind::Card(ref card_id) = group.state.kind else {
                continue;
            };
            let Some(def) = self.catalog.peek(card_id) else {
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
                        self.spell_face_blocker(seat, group.id, card_id, face)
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
        for c in self.castable_outside_hand(seat) {
            if usable(c.group_id) {
                continue;
            }
            if let Some(reason) =
                self.spell_blocker(seat, c.group_id, &c.card_id, &c.face, &c.costs)
            {
                blocked.push(BlockedCard {
                    group_id: c.group_id,
                    reason,
                });
            }
        }
        if let Some(companion) = self.waiting_companion(seat)
            && !usable(companion)
        {
            let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
            let reason = if main_phase && seat == self.active_player && self.stack.runs.is_empty() {
                CastBlock::NotEnoughMana
            } else {
                CastBlock::WrongTiming
            };
            blocked.push(BlockedCard {
                group_id: companion,
                reason,
            });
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
                    && let Some(def) = self.catalog.peek(card_id)
                {
                    let can_play_land = def.is_land() || def.faces.iter().any(|f| f.is_land());
                    if can_play_land {
                        actions.push(PriorityAction::PlayLand { group_id: group.id });
                    }
                }
            }
        }

        // A land card in the graveyard that an effect lets the seat play (rule 400.7i).
        if self.land_play_blocker(seat).is_none() {
            for group in &self.players[seat].graveyard.runs {
                if let ObjectKind::Card(ref card_id) = group.state.kind
                    && let Some(def) = self.catalog.get(card_id)
                    && def.is_land()
                    && self.may_use_from_graveyard(seat, &def)
                {
                    actions.push(PriorityAction::PlayLand { group_id: group.id });
                }
            }
        }

        // 2. Cast Spell (rule 601.2)
        for group in &self.players[seat].hand.groups {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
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
                        .spell_face_blocker(seat, group.id, card_id, face)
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

        // 2b. Cards outside the hand the seat has a way to cast: flashback (rule 702.34a) and
        // an Adventure card on an adventure (rule 715.3d).
        for c in self.castable_outside_hand(seat) {
            if self
                .spell_blocker(seat, c.group_id, &c.card_id, &c.face, &c.costs)
                .is_none()
            {
                actions.push(PriorityAction::CastSpell {
                    group_id: c.group_id,
                });
            }
        }

        // 2c. The companion, a special action (rule 116.2g).
        if let Some(companion) = self.waiting_companion(seat)
            && self.companion_action_legal(seat, companion)
        {
            actions.push(PriorityAction::TakeCompanion {
                group_id: companion,
            });
        }

        // 2d. Special actions: unlocking a door and turning a permanent face up.
        actions.extend(self.unlock_actions(seat));
        actions.extend(self.face_up_actions(seat));
        // 2d. Special actions of cards and permanents (rules 116.2d, 116.2e).
        actions.extend(self.special_action_choices(seat));

        // 3. Activate non-mana ability (rule 602, 606)
        for group in &self.battlefield.groups {
            if self.effective_controller(group) != seat {
                continue;
            }
            if !self.has_card_def(&group.state.kind) {
                continue;
            }
            for (idx, ab) in self.abilities_in_play(group).iter().enumerate() {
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
                // Effects that make activated abilities cost more or less (rule 602.1e).
                let adjusted = self.activation_costs(group, costs, false);
                let costs = &adjusted;
                // A player can't begin to activate a prohibited ability (rule 602.5).
                if self.activation_prohibited(group, false) {
                    continue;
                }

                // Restriction checks
                let sorcery_speed = is_loyalty
                    || restrictions.contains(&mtg_ir::ability::ActivationRestriction::SorcerySpeed);
                if sorcery_speed && !(main_phase && is_active && stack_empty) {
                    continue;
                }
                if restrictions.iter().any(|r| {
                    matches!(
                        r,
                        mtg_ir::ability::ActivationRestriction::CombatTiming(t)
                            if !self.combat_timing_allows(t)
                    )
                }) {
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
                let class_level = group.state.class_level.max(1);
                if restrictions.iter().any(|r| match r {
                    mtg_ir::ability::ActivationRestriction::ClassLevelIs(n) => class_level != *n,
                    mtg_ir::ability::ActivationRestriction::ClassLevelAtLeast(n) => {
                        class_level < *n
                    }
                    mtg_ir::ability::ActivationRestriction::Solved => !group.state.solved,
                    mtg_ir::ability::ActivationRestriction::ChargeAtLeast(n) => {
                        group
                            .state
                            .counters
                            .get(&mtg_ir::obj_ref::CounterKind::Charge)
                            .and_then(|q| q.to_i64())
                            .unwrap_or(0)
                            < i64::from(*n)
                    }
                    _ => false,
                }) {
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
                        Cost::SacrificeGranter => {
                            let granter = self.compute_characteristics(group).ability_granter(idx);
                            if !self.can_sacrifice_granter(seat, granter) {
                                can_pay = false;
                                break;
                            }
                        }
                        Cost::Sacrifice { filter, count } => {
                            if !self.can_pay_sacrifice(seat, group.id, filter, count) {
                                can_pay = false;
                                break;
                            }
                        }
                        Cost::PayLife(val) => {
                            let Some(q) = self.eval_defined_simple_value(val, seat) else {
                                can_pay = false;
                                break;
                            };
                            if matches!(
                                val,
                                Value::Fixed(_) | Value::CommanderColorIdentityCount(_)
                            ) && !self.can_pay_life(seat, &q)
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
                        Cost::Station => {
                            // Another untapped creature with power (rule 702.184a).
                            if self.crew_options(seat, group.id).is_empty() {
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
                        Cost::Untap => {
                            if !self.can_pay_untap_cost(group) {
                                can_pay = false;
                                break;
                            }
                        }
                        Cost::PayPlayerCounters { kind, count } => {
                            if !self.can_pay_player_counters_cost(seat, *kind, count) {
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
                        Cost::Flashback(_)
                        | Cost::Morph(_)
                        | Cost::Mutate(_)
                        | Cost::Megamorph(_)
                        | Cost::Disguise(_)
                        | Cost::ManaCostOf(_)
                        | Cost::ExileSelfFromGraveyard => {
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
                    qty: activation_qty(costs, group),
                    is_mana_ability: false,
                });
            }
        }

        // 3b. Abilities of cards in the graveyard (rule 113.6j)
        actions.extend(self.graveyard_activation_actions(seat));

        // 4. Activate mana ability (rule 605)
        actions.extend(self.mana_ability_actions(seat));

        actions
    }

    /// The mana abilities the player can activate now (rule 605), also while paying a cost.
    pub fn mana_ability_actions(&self, seat: usize) -> Vec<PriorityAction> {
        let mut actions = Vec::new();
        for group in &self.battlefield.groups {
            if self.effective_controller(group) == seat && self.has_card_def(&group.state.kind) {
                for (idx, ab) in self.abilities_in_play(group).iter().enumerate() {
                    if let Ability::Activated {
                        costs,
                        is_mana_ability: true,
                        ..
                    } = ab
                        && !self.activation_prohibited(group, true)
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
                                Cost::SacrificeGranter => {
                                    let granter =
                                        self.compute_characteristics(group).ability_granter(idx);
                                    if !self.can_sacrifice_granter(seat, granter) {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::DiscardCard(count) => {
                                    if !self.can_pay_discard(seat, count) {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::Sacrifice { filter, count } => {
                                    if !self.can_pay_sacrifice(seat, group.id, filter, count) {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::PayLife(val) => {
                                    if let Value::Fixed(q) = val
                                        && !self.can_pay_life(seat, q)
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
                                Cost::Untap => {
                                    can_pay = false;
                                    break;
                                }
                                Cost::PayPlayerCounters { kind, count } => {
                                    if !self.can_pay_player_counters_cost(seat, *kind, count) {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::Loyalty(_)
                                | Cost::Crew(_)
                                | Cost::Station
                                | Cost::Kicker(_)
                                | Cost::Flashback(_)
                                | Cost::Morph(_)
                                | Cost::Mutate(_)
                                | Cost::Megamorph(_)
                                | Cost::Disguise(_)
                                | Cost::ExileSelfFromGraveyard
                                | Cost::ManaCostOf(_) => {
                                    can_pay = false;
                                    break;
                                }
                            }
                        }

                        if can_pay {
                            actions.push(PriorityAction::ActivateAbility {
                                group_id: group.id,
                                ability_index: idx,
                                qty: activation_qty(costs, group),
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

/// How many of a pile can activate an ability at once. A pile has only one granting object to
/// sacrifice, so its members then activate one at a time (rule 201.5a).
fn activation_qty(costs: &[Cost], group: &crate::object::Group) -> crate::qty::Qty {
    if costs.contains(&Cost::SacrificeGranter) {
        crate::qty::Qty::ONE
    } else {
        group.qty.clone()
    }
}

impl Game {
    pub(crate) fn apply_pass_priority(&mut self) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        match req {
            DecisionRequest::Priority { seat, .. } => {
                let current_seat = *seat;
                self.pending_request = None;
                let alive = self.players.iter().filter(|p| !p.lost).count();
                self.consecutive_passes += 1;
                self.decision_log.push(Decision::PassPriority);

                if self.consecutive_passes >= alive {
                    self.consecutive_passes = 0;

                    // Rule 117.4: If the stack is not empty, the top object resolves!
                    if !self.stack.runs.is_empty() {
                        self.resolve_top_of_stack();
                        self.release_pins();
                        if let Some(go) = self.check_state_based_actions() {
                            self.stage = GameStage::Over(go.clone());
                            self.pending_request = Some(DecisionRequest::GameOver(go));
                            return Ok(());
                        }
                        if self.pending_request.is_some() {
                            return Ok(());
                        }
                        self.collect_triggers();
                        if let Some(req) = self.process_pending_triggers_apnap() {
                            self.pending_request = Some(req);
                            self.priority_player = Some(self.active_player);
                            return Ok(());
                        }
                        self.priority_player = Some(self.active_player);
                        if self.check_mandatory_loop() {
                            return Ok(());
                        }
                    } else {
                        // Stack is empty: advance to next step
                        for p in &mut self.players {
                            p.mana_pool.empty();
                        }

                        if self.step == Step::DeclareBlockers {
                            if self.has_first_strike_combatants() {
                                self.step = Step::FirstStrikeCombatDamage;
                            } else {
                                self.step = Step::CombatDamage;
                            }
                            self.phase = self.step.phase();
                            self.check_step_triggers(self.step);
                            self.priority_player = Some(self.active_player);
                        } else if let Some(next_step) = {
                            let from = self.step;
                            self.next_step_after(from)
                        } {
                            if self.step == Step::EndOfCombat {
                                self.end_combat();
                            }
                            self.step = next_step;
                            self.phase = self.step.phase();
                            if self.step == Step::PreCombatMain {
                                self.advance_sagas();
                            }
                            self.check_step_triggers(self.step);
                            if self.step.receives_priority() {
                                self.priority_player = Some(self.active_player);
                            } else {
                                self.priority_player = None;
                            }
                        } else {
                            self.step = Step::Cleanup;
                            self.priority_player = None;
                        }
                    }
                } else {
                    self.priority_player = Some(self.next_alive(current_seat));
                }

                Ok(())
            }
            _ => Err(DecisionError::InvalidDecision(
                "PassPriority is only valid when holding priority".to_string(),
            )),
        }
    }
}
