use crate::decision::{AbilityBlock, BlockedAbility, BlockedCard, CastBlock, PriorityAction};
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{Game, PendingCast};
use crate::keywords::Source;
use crate::keywords::aftermath::{halves, halves_castable_outside_graveyard, has_aftermath};
use crate::object::{Group, GroupId, ObjectKind, PlayerId};
use crate::turn::Step;
use mtg_ir::Ability;
use mtg_ir::CardFace;
use mtg_ir::CardLayout;
use mtg_ir::KeywordId;
use mtg_ir::cost::Cost;
use mtg_ir::mana::ManaCost;
use mtg_ir::obj_ref::{CounterKind, Value};

pub(crate) struct OutsideHandCast {
    pub(crate) group_id: GroupId,
    pub(crate) card_id: String,
    pub(crate) face: CardFace,
    pub(crate) costs: Vec<ManaCost>,
}

fn faces_castable_from_hand(def: &crate::catalog::CardDef) -> Vec<&CardFace> {
    if def.faces.is_empty() {
        return vec![&def.face];
    }
    if matches!(
        def.layout,
        CardLayout::Prepare | CardLayout::Transform | CardLayout::Flip
    ) {
        return vec![&def.faces[0]];
    }
    def.faces
        .iter()
        .filter(|face| !has_aftermath(face))
        .collect()
}

impl Game {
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

    fn land_play_blocker(&self, seat: usize) -> Option<CastBlock> {
        let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
        if !(main_phase && seat == self.active_player && self.stack.is_empty()) {
            Some(CastBlock::WrongTiming)
        } else if self.lands_played_this_turn >= self.land_plays_allowed(seat) {
            Some(CastBlock::LandAlreadyPlayed)
        } else {
            None
        }
    }

    pub(crate) fn spell_face_blocker(
        &self,
        seat: usize,
        group_id: GroupId,
        card_id: &str,
        face: &CardFace,
    ) -> Option<CastBlock> {
        let costs = self.face_cast_costs(seat, group_id, face);
        let castable_face_down = face
            .alternative_costs
            .iter()
            .any(|c| matches!(c, Cost::Morph(_) | Cost::Megamorph(_) | Cost::Disguise(_)));
        match self.spell_blocker(seat, group_id, card_id, face, &costs) {
            Some(_) if castable_face_down => self.spell_blocker(
                seat,
                group_id,
                card_id,
                crate::facedown::face_down_face(),
                &[crate::facedown::face_down_cast_cost()],
            ),
            Some(_)
                if self
                    .find_pending_spell_group(seat, group_id, false)
                    .is_some_and(|card| {
                        self.bestow_blocker(seat, card, card_id, false).is_none()
                    }) =>
            {
                None
            }
            face_up => face_up,
        }
    }

    fn outside_hand_blocker(&self, seat: usize, cast: &OutsideHandCast) -> Option<CastBlock> {
        self.plotted_card_waits(seat, cast.group_id)
            .or_else(|| self.warped_card_waits(seat, cast.group_id))
            .or_else(|| {
                self.spell_blocker(seat, cast.group_id, &cast.card_id, &cast.face, &cast.costs)
                    .filter(|_| !self.can_bestow_from_outside_hand(seat, cast))
            })
    }

    fn can_bestow_from_outside_hand(&self, seat: usize, cast: &OutsideHandCast) -> bool {
        let Some(def) = self
            .catalog
            .peek(&cast.card_id)
            .filter(|def| def.bestowed_face.is_some())
        else {
            return false;
        };
        let in_graveyard = self.find_pending_spell_group(seat, cast.group_id, true);
        let Some(card) =
            in_graveyard.or_else(|| self.find_pending_spell_group(seat, cast.group_id, false))
        else {
            return false;
        };
        let allowed = match in_graveyard {
            Some(card) => {
                self.may_cast_from_graveyard_without_flashback(seat, card, def)
                    || !self.bestow_from_graveyard(card, &def.face).is_empty()
            }
            None => card.state.may_cast_alt_cost.is_none(),
        };
        allowed
            && self
                .bestow_blocker(seat, card, &cast.card_id, in_graveyard.is_some())
                .is_none()
    }

    pub(crate) fn face_cast_costs(
        &self,
        seat: usize,
        group_id: GroupId,
        face: &CardFace,
    ) -> Vec<ManaCost> {
        let mut costs: Vec<ManaCost> = face
            .mana_cost
            .iter()
            .chain(face.alternative_costs.iter().filter_map(|c| match c {
                Cost::Mana(mc) => Some(mc),
                _ => None,
            }))
            .cloned()
            .collect();
        costs.extend(self.alternative_cast_costs(seat, group_id, face));
        costs.extend(self.costs_when_bargained(seat, group_id, face));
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
                .get_legal_target_choices(
                    seat,
                    &Self::mutate_target_spec(seat).filter,
                    Some(Source::spell(group_id, face)),
                )
                .is_empty()
        {
            costs.extend(mutate);
        }
        costs
    }

    pub(crate) fn spell_has_timing(
        &self,
        seat: usize,
        face: &CardFace,
        as_though_flash: bool,
    ) -> bool {
        face.is_instant() || face.has_flash() || as_though_flash || self.has_sorcery_timing(seat)
    }

    pub(crate) fn has_sorcery_timing(&self, seat: usize) -> bool {
        matches!(self.step, Step::PreCombatMain | Step::PostCombatMain)
            && seat == self.active_player
            && self.stack.is_empty()
    }

    pub(crate) fn pending_cast_has_timing(&self, pending: &PendingCast, face: &CardFace) -> bool {
        self.pending_resolution.is_some()
            || pending
                .keyword_cast
                .as_ref()
                .is_some_and(|cast| crate::alternative_casts::is_cast_at_any_time(cast.keyword))
            || self
                .find_cast_spell_info(pending.seat, pending.spell_group_id, pending.from_graveyard)
                .is_ok_and(|(card_id, _)| {
                    let flash = self
                        .cast_permissions(pending.seat, &card_id, face)
                        .as_though_flash;
                    self.spell_has_timing(pending.seat, face, flash)
                })
    }

    pub(crate) fn spell_blocker(
        &self,
        seat: usize,
        group_id: GroupId,
        card_id: &str,
        face: &CardFace,
        costs: &[ManaCost],
    ) -> Option<CastBlock> {
        let permissions = self.cast_permissions(seat, card_id, face);
        if self.split_second_holds() {
            return Some(CastBlock::SplitSecond);
        }
        if permissions.prohibited {
            return Some(CastBlock::Prohibited);
        }
        let offerings = self.permanents_to_offer(seat, group_id, face);
        let mut has_timing = self.spell_has_timing(seat, face, permissions.as_though_flash);
        let sneaks = if has_timing {
            Vec::new()
        } else {
            self.sneak_costs(seat, group_id, card_id, face)
        };
        let costs = if sneaks.is_empty() {
            costs
        } else {
            has_timing = true;
            &sneaks
        };
        if !has_timing && offerings.is_empty() {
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

        if face
            .supertypes
            .contains(&mtg_ir::card_type::SuperType::Legendary)
            && (face.is_instant() || face.is_sorcery())
            && !self.controls_legendary_creature_or_walker(seat)
        {
            return Some(CastBlock::NeedsLegend);
        }

        let must_pay_instead = Self::behold_cost(face)
            .and_then(|(filter, _, or_pay)| {
                or_pay
                    .as_ref()
                    .filter(|_| self.behold_options(seat, group_id, filter).is_empty())
            })
            .cloned()
            .unwrap_or_default();
        let keyword_cost = crate::keyword_costs::keyword_cost(&face.additional_costs);
        let mode_costs = self.least_mode_costs(seat, group_id, face);
        let mode_costs = if mode_costs.is_empty() {
            vec![ManaCost::default()]
        } else {
            mode_costs
        };
        let priced = costs
            .iter()
            .flat_map(|cost| mode_costs.iter().map(move |mode| cost.add(mode)));
        let can_afford = priced.into_iter().any(|cost| {
            let total_cost = self.compute_face_cost(
                seat,
                &cost.add(&must_pay_instead),
                Some((card_id, face)),
                0,
                None,
                None,
            );
            let affordable =
                |total: &ManaCost| self.can_afford_spell(seat, total, group_id, card_id);
            (has_timing && affordable(&total_cost)
                || offerings
                    .iter()
                    .any(|(_, less)| affordable(&total_cost.reduce(less))))
                && (keyword_cost.is_none()
                    || self.can_pay_spell_keyword_cost(seat, group_id, face, &total_cost))
        });
        let emerges = has_timing
            && (self.can_emerge(seat, group_id, card_id, face)
                || self.can_harmonize(seat, group_id, face));
        if costs.is_empty() && !emerges {
            return Some(CastBlock::CannotPayCost);
        }
        if !can_afford && !emerges {
            return Some(match keyword_cost {
                Some(
                    Cost::CollectEvidence(_)
                    | Cost::Forage
                    | Cost::ExileOthersFromGraveyard(_)
                    | Cost::Blight(_)
                    | Cost::Champion { .. }
                    | Cost::Craft { .. }
                    | Cost::ReturnToHand { .. }
                    | Cost::HandCard { .. }
                    | Cost::TapUntapped { .. },
                ) => CastBlock::CannotPayCost,
                _ => CastBlock::NotEnoughMana,
            });
        }

        if let Some(modes) = face.modal_modes()
            && !modes.allow_repeat
            && self
                .legal_mode_indices(seat, modes, Some(Source::spell(group_id, face)))
                .len()
                < modes.min_max().0
        {
            return Some(CastBlock::NoLegalModes);
        }
        if let Some(modes) = face.modal_modes()
            && modes.allow_repeat
            && self
                .legal_mode_indices(seat, modes, Some(Source::spell(group_id, face)))
                .is_empty()
        {
            return Some(CastBlock::NoLegalModes);
        }

        if face.modal_modes().is_none()
            && !self.spell_targets_choosable(seat, group_id, face, None)
            && !self.can_cast_for_other_targets(seat, group_id, card_id, face)
        {
            return Some(CastBlock::NoLegalTargets);
        }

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

    fn castable_outside_hand(&self, seat: usize) -> Vec<OutsideHandCast> {
        let mut cards = Vec::new();
        cards.extend(self.adventures_in_exile(seat));
        cards.extend(self.exiled_cards_player_may_cast(seat));
        cards.extend(self.face_down_exiled_spells(seat));
        cards.extend(self.foretold_spells(seat));
        cards.extend(self.plotted_spells(seat));
        cards.extend(self.warped_spells(seat));
        cards.extend(self.prepared_spells(seat));
        cards.extend(self.commanders_in_command_zone(seat));
        cards.extend(self.library_top_spell(seat));
        cards.extend(self.spells_castable_from_graveyard(seat));
        cards.extend(self.keyword_spells_in_graveyard(seat));
        let given = self.graveyard_spells_given_permission(seat, &cards);
        cards.extend(given);
        cards
    }

    /// Adventurer cards the player owns that are on an adventure in exile (rule 715.4).
    fn adventures_in_exile(&self, seat: usize) -> Vec<OutsideHandCast> {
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
        cards
    }

    /// Exiled cards an effect lets the player cast.
    fn exiled_cards_player_may_cast(&self, seat: usize) -> Vec<OutsideHandCast> {
        let mut cards = Vec::new();
        for group in &self.exile.groups {
            if group.state.may_cast_by == Some(seat)
                && let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
                && !def.is_land()
            {
                for face in halves_castable_outside_graveyard(def) {
                    if let Some(cost) = group
                        .state
                        .may_cast_alt_cost
                        .as_ref()
                        .or(face.mana_cost.as_ref())
                    {
                        cards.push(OutsideHandCast {
                            group_id: group.id,
                            card_id: card_id.clone(),
                            face: face.clone(),
                            costs: vec![cost.clone()],
                        });
                    }
                }
            }
        }
        cards
    }

    /// Cards the player exiled face down and may cast (rule 601.3f).
    fn face_down_exiled_spells(&self, seat: usize) -> Vec<OutsideHandCast> {
        let mut cards = Vec::new();
        for group in &self.exile.groups {
            if group.state.face_down
                && group.state.face_down_viewers.contains(&PlayerId(seat))
                && let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
                && !def.is_land()
            {
                let mut spells = self.face_down_exile_spells(seat, def);
                let now = spells.iter().position(|(face, cost)| {
                    self.spell_blocker(seat, group.id, card_id, face, std::slice::from_ref(cost))
                        .is_none()
                });
                if !spells.is_empty() {
                    let (face, cost) = spells.swap_remove(now.unwrap_or(0));
                    cards.push(OutsideHandCast {
                        group_id: group.id,
                        card_id: card_id.clone(),
                        face,
                        costs: vec![cost],
                    });
                }
            }
        }
        cards
    }

    fn foretold_spells(&self, seat: usize) -> Vec<OutsideHandCast> {
        let mut cards = Vec::new();
        for group in &self.exile.groups {
            if group.state.foretold.is_some()
                && group.state.owner.0 == seat
                && let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
            {
                for face in halves(def).into_iter().filter(|face| !face.is_land()) {
                    let costs = self
                        .foretold_casts(seat, group, face)
                        .iter()
                        .filter(|cast| self.can_pay_keyword_cast(seat, group.id, cast))
                        .map(|cast| self.keyword_mana(seat, cast.keyword, cast.mana()))
                        .collect();
                    cards.push(OutsideHandCast {
                        group_id: group.id,
                        card_id: card_id.clone(),
                        face: face.clone(),
                        costs,
                    });
                }
            }
        }
        cards
    }

    /// The spell halves of prepared cards the player owns in exile.
    fn prepared_spells(&self, seat: usize) -> Vec<OutsideHandCast> {
        let mut cards = Vec::new();
        for group in &self.exile.groups {
            if group.state.owner.0 == seat
                && group.state.prepare_copy
                && let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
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
        cards
    }

    /// The player's commanders in the command zone, with commander tax (rule 903.8).
    fn commanders_in_command_zone(&self, seat: usize) -> Vec<OutsideHandCast> {
        let mut cards = Vec::new();
        for group in &self.command.groups {
            if group.state.owner.0 == seat
                && let Some(commander) = group.state.commander
                && let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
                && !def.is_land()
                && let Some(cost) = group
                    .state
                    .may_cast_alt_cost
                    .as_ref()
                    .or(def.face.mana_cost.as_ref())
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
        cards
    }

    /// The top card of the player's library, when an effect lets the player cast it.
    fn library_top_spell(&self, seat: usize) -> Vec<OutsideHandCast> {
        let mut cards = Vec::new();
        if let Some(group) = self.players[seat].library.top()
            && self.has_library_top_ability(
                seat,
                &mtg_ir::continuous::ContinuousModification::MayCastFromLibraryTop,
            )
            && let ObjectKind::Card(ref card_id) = group.state.kind
            && let Some(def) = self.catalog.peek(card_id)
            && !def.is_land()
        {
            for face in halves_castable_outside_graveyard(def) {
                if let Some(cost) = &face.mana_cost {
                    cards.push(OutsideHandCast {
                        group_id: group.id,
                        card_id: card_id.clone(),
                        face: face.clone(),
                        costs: vec![cost.clone()],
                    });
                }
            }
        }
        cards
    }

    /// Cards in the player's graveyard whose own ability lets them be cast from there.
    fn spells_castable_from_graveyard(&self, seat: usize) -> Vec<OutsideHandCast> {
        let mut cards = Vec::new();
        for group in self.players[seat].graveyard.iter_top_to_bottom() {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
                && !def.is_land()
                && let Some(cost) = def.face.mana_cost.as_ref()
                && let Some((ab_idx, _)) =
                    def.face
                        .abilities
                        .iter()
                        .enumerate()
                        .find(|(_, a)| match a {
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
                self.record_static_rule_hit_by_state(&group.state, ab_idx);
                cards.push(OutsideHandCast {
                    group_id: group.id,
                    card_id: card_id.clone(),
                    face: def.face.clone(),
                    costs: vec![cost.clone()],
                });
            }
        }
        cards
    }

    pub(crate) fn may_cast_from_graveyard_without_flashback(
        &self,
        seat: usize,
        group: &Group,
        def: &crate::catalog::CardDef,
    ) -> bool {
        self.spells_castable_from_graveyard(seat)
            .iter()
            .any(|cast| cast.group_id == group.id)
            || self
                .graveyard_cast_gains(seat, &def.card_id, &def.face)
                .is_some()
    }

    fn keyword_spells_in_graveyard(&self, seat: usize) -> Vec<OutsideHandCast> {
        let mut cards = Vec::new();
        for group in self.players[seat].graveyard.iter_top_to_bottom() {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
            {
                for face in halves(def) {
                    let casts = self.graveyard_keyword_casts(seat, group, face);
                    let payable: Vec<ManaCost> = casts
                        .iter()
                        .filter(|cast| self.can_pay_keyword_cast(seat, group.id, cast))
                        .map(|cast| self.keyword_mana(seat, cast.keyword, cast.mana()))
                        .collect();
                    if !casts.is_empty() {
                        let bestowed = def.bestowed_face.as_ref().filter(|_| {
                            casts
                                .iter()
                                .all(|cast| cast.keyword == mtg_ir::KeywordId::Bestow)
                        });
                        cards.push(OutsideHandCast {
                            group_id: group.id,
                            card_id: card_id.clone(),
                            face: bestowed
                                .unwrap_or_else(|| {
                                    crate::keywords::disturb::face_cast_with(def, face, &casts)
                                })
                                .clone(),
                            costs: payable,
                        });
                    }
                }
            }
        }
        cards
    }

    /// Other cards in the player's graveyard that an effect lets the player cast.
    fn graveyard_spells_given_permission(
        &self,
        seat: usize,
        listed: &[OutsideHandCast],
    ) -> Vec<OutsideHandCast> {
        let mut cards = Vec::new();
        for group in self.players[seat].graveyard.iter_top_to_bottom() {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
                && !def.is_land()
                && !listed.iter().any(|c| c.group_id == group.id)
                && def.face.mana_cost.is_some()
                && self
                    .graveyard_cast_gains(seat, card_id, &def.face)
                    .is_some()
            {
                cards.push(OutsideHandCast {
                    group_id: group.id,
                    card_id: card_id.clone(),
                    face: def.face.clone(),
                    costs: self.face_cast_costs(seat, group.id, &def.face),
                });
            }
        }
        cards
    }

    pub fn castable_outside_hand_ids(&self, seat: usize) -> Vec<GroupId> {
        let mut ids: Vec<GroupId> = self
            .castable_outside_hand(seat)
            .into_iter()
            .map(|c| c.group_id)
            .collect();
        ids.dedup();
        for group in self.players[seat].graveyard.iter_top_to_bottom() {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
                && def.is_land()
                && (self.may_play_land_from_graveyard(seat, card_id, &def.face)
                    || self.may_play_land_with_mayhem(group))
            {
                ids.push(group.id);
            }
        }
        ids.extend(self.waiting_companion(seat));
        for action in self.graveyard_activation_actions(seat) {
            if let PriorityAction::ActivateAbility { group_id, .. } = action
                && !ids.contains(&group_id)
            {
                ids.push(group_id);
            }
        }
        ids
    }

    pub fn blocked_cards(&self, seat: usize, actions: &[PriorityAction]) -> Vec<BlockedCard> {
        let usable = |id: GroupId| {
            actions.iter().any(|a| match a {
                PriorityAction::PlayLand { group_id }
                | PriorityAction::CastSpell { group_id }
                | PriorityAction::TakeCompanion { group_id }
                | PriorityAction::Special { group_id, .. }
                | PriorityAction::ActivateAbility { group_id, .. } => *group_id == id,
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
            let faces = faces_castable_from_hand(def);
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
            let waits = self
                .exile
                .find(c.group_id)
                .and_then(|group| group.state.foretold.as_ref())
                .is_some_and(|foretold| foretold.turn == self.turn_number);
            let reason = if waits {
                Some(CastBlock::ForetoldThisTurn)
            } else {
                self.outside_hand_blocker(seat, &c)
            };
            if let Some(reason) = reason {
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
            let reason = if main_phase && seat == self.active_player && self.stack.is_empty() {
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

    #[allow(clippy::too_many_arguments)]
    fn ability_blocker(
        &self,
        seat: usize,
        group: &Group,
        idx: usize,
        costs: &[Cost],
        effects: &[mtg_ir::Effect],
        restrictions: &[mtg_ir::ability::ActivationRestriction],
        is_loyalty: bool,
        sorcery_time: bool,
        keyword: Option<mtg_ir::KeywordId>,
    ) -> Result<Vec<Cost>, AbilityBlock> {
        use mtg_ir::ability::ActivationRestriction as R;
        let adjusted = self.activation_costs(group, costs, false, keyword);
        if self.activation_prohibited(group, false) {
            return Err(if self.split_second_holds() {
                AbilityBlock::SplitSecond
            } else {
                AbilityBlock::Prohibited
            });
        }
        if (is_loyalty || restrictions.contains(&R::SorcerySpeed)) && !sorcery_time {
            return Err(AbilityBlock::WrongTiming);
        }
        if restrictions.contains(&R::YourUpkeep) && !self.is_upkeep_of(seat) {
            return Err(AbilityBlock::WrongTiming);
        }
        if restrictions
            .iter()
            .any(|r| matches!(r, R::CombatTiming(t) if !self.combat_timing_allows(t)))
        {
            return Err(AbilityBlock::WrongTiming);
        }
        let used = group
            .state
            .activations_this_turn
            .get(&idx)
            .copied()
            .unwrap_or(0)
            > 0;
        if restrictions.contains(&R::OncePerTurn) && used {
            return Err(AbilityBlock::OncePerTurn);
        }
        if self.is_used_up(seat, group, idx, restrictions, keyword) {
            return Err(AbilityBlock::AlreadyUsed);
        }
        if is_loyalty && group.state.loyalty_activated_this_turn {
            return Err(AbilityBlock::OncePerTurn);
        }
        let class_level = group.state.class_level.max(1);
        let charge = group
            .state
            .counters
            .get(&CounterKind::Charge)
            .and_then(|q| q.to_i64())
            .unwrap_or(0);
        if restrictions.iter().any(|r| match r {
            R::ClassLevelIs(n) => class_level != *n,
            R::ClassLevelAtLeast(n) => class_level < *n,
            R::Solved => !group.state.solved,
            R::ChargeAtLeast(n) => charge < i64::from(*n),
            R::AttackedThisTurn => !group.state.attacked_this_turn,
            R::OnlyIf(_) => !self.activation_condition_holds(seat, group.id, r),
            _ => false,
        }) {
            return Err(AbilityBlock::ConditionNotMet);
        }
        for cost in &adjusted {
            self.cost_blocker(seat, group, idx, cost, &adjusted)?;
        }
        let specs: Vec<_> = effects
            .iter()
            .flat_map(|eff| eff.targets_for_modes(&[]))
            .cloned()
            .collect();
        if !self.targets_choosable(seat, Some(Source::ability_of(group.id)), &specs) {
            return Err(AbilityBlock::NoLegalTargets);
        }
        Ok(adjusted)
    }

    fn cost_blocker(
        &self,
        seat: usize,
        group: &Group,
        idx: usize,
        cost: &Cost,
        costs: &[Cost],
    ) -> Result<(), AbilityBlock> {
        let payable = match cost {
            Cost::Tap => {
                if group.state.tapped || self.declaring_attackers.contains(&group.id) {
                    return Err(AbilityBlock::Tapped);
                }
                if !self.can_pay_tap_cost(group) {
                    return Err(AbilityBlock::SummoningSick);
                }
                true
            }
            Cost::Loyalty(delta) => {
                let loyalty = group
                    .state
                    .counters
                    .get(&CounterKind::Loyalty)
                    .and_then(|q| q.to_i64())
                    .unwrap_or(0);
                if *delta < 0 && loyalty < -*delta {
                    return Err(AbilityBlock::NotEnoughLoyalty);
                }
                true
            }
            Cost::SacrificeSelf => true,
            Cost::SacrificeGranter => {
                let granter = self.compute_characteristics(group).ability_granter(idx);
                self.can_sacrifice_granter(seat, granter)
            }
            Cost::Sacrifice { filter, count } => {
                self.can_pay_sacrifice(seat, group.id, filter, count)
            }
            Cost::PayLife(val) => match self.eval_defined_simple_value(val, seat) {
                None => false,
                Some(q) => {
                    !matches!(val, Value::Fixed(_) | Value::CommanderColorIdentityCount(_))
                        || self.can_pay_life(seat, &q)
                }
            },
            Cost::Mana(mc) => {
                let uses_source = costs
                    .iter()
                    .any(|c| matches!(c, Cost::Tap | Cost::SacrificeSelf));
                let affordable = if uses_source {
                    self.can_afford_without(seat, mc, group.id, None)
                } else {
                    self.can_afford(seat, mc)
                };
                if !affordable {
                    return Err(AbilityBlock::NotEnoughMana);
                }
                true
            }
            Cost::Station => !self
                .crew_options(seat, group.id, KeywordId::Station)
                .is_empty(),
            Cost::Crew(power) => self.has_the_power(seat, group.id, KeywordId::Crew, *power)?,
            Cost::Saddle(power) => self.has_the_power(seat, group.id, KeywordId::Saddle, *power)?,
            Cost::Waterbend(_)
            | Cost::CollectEvidence(_)
            | Cost::Forage
            | Cost::ExileOthersFromGraveyard(_)
            | Cost::Blight(_)
            | Cost::Champion { .. }
            | Cost::Teamwork(_)
            | Cost::PromiseGift(_)
            | Cost::Craft { .. }
            | Cost::ReturnToHand { .. }
            | Cost::HandCard { .. }
            | Cost::TapUntapped { .. }
            | Cost::Optional { .. } => {
                let payable = self.can_pay_ability_keyword_cost(seat, group.id, cost, costs);
                if !payable && matches!(cost, Cost::Waterbend(_)) {
                    return Err(AbilityBlock::NotEnoughMana);
                }
                payable
            }
            Cost::Untap => self.can_pay_untap_cost(group),
            Cost::ExertSelf => true,
            Cost::PayPlayerCounters { kind, count } => {
                self.can_pay_player_counters_cost(seat, *kind, count)
            }
            Cost::RemoveCounters { counter, count } => {
                group.state.has_counters_to_remove(*counter, count)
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
                hand_count >= req
            }
            Cost::Mill(n) => self.can_mill(seat, *n),
            Cost::Morph(_)
            | Cost::Mutate(_)
            | Cost::Megamorph(_)
            | Cost::Disguise(_)
            | Cost::GenericMana(_)
            | Cost::PerCounter { .. }
            | Cost::ManaCostOf(_)
            | Cost::MayExileFromGraveyard { .. }
            | Cost::Behold { .. }
            | Cost::ExileSelfFromGraveyard
            | Cost::DiscardSelf
            | Cost::RevealSelfFromHand => false,
        };
        if payable {
            Ok(())
        } else {
            Err(AbilityBlock::CannotPayCost)
        }
    }

    pub fn blocked_abilities(&self, seat: usize) -> Vec<BlockedAbility> {
        self.priority_choices(seat).1
    }

    pub fn legal_priority_actions(&self, seat: usize) -> Vec<PriorityAction> {
        self.priority_choices(seat).0
    }

    pub(crate) fn priority_choices(
        &self,
        seat: usize,
    ) -> (Vec<PriorityAction>, Vec<BlockedAbility>) {
        let mut actions = self.land_plays(seat);
        actions.extend(self.castable_hand_spells(seat));
        actions.extend(self.castable_spells_outside_hand(seat));
        if let Some(companion) = self.waiting_companion(seat)
            && self.companion_action_legal(seat, companion)
        {
            actions.push(PriorityAction::TakeCompanion {
                group_id: companion,
            });
        }
        actions.extend(self.unlock_actions(seat));
        actions.extend(self.face_up_actions(seat));
        actions.extend(self.special_action_choices(seat));
        let (abilities, blocked) = self.battlefield_ability_choices(seat);
        actions.extend(abilities);
        actions.extend(self.graveyard_activation_actions(seat));
        actions.extend(self.hand_activation_actions(seat));
        actions.extend(self.command_zone_activation_actions(seat));
        actions.extend(self.mana_ability_actions(seat));
        (actions, blocked)
    }

    /// The lands the player may play from the hand, and from the graveyard when an effect
    /// allows it.
    fn land_plays(&self, seat: usize) -> Vec<PriorityAction> {
        let mut actions = Vec::new();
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

        if self.land_play_blocker(seat).is_none() {
            for group in self.players[seat].graveyard.iter_top_to_bottom() {
                if let ObjectKind::Card(ref card_id) = group.state.kind
                    && let Some(def) = self.catalog.peek(card_id)
                    && def.is_land()
                    && (self.may_play_land_from_graveyard(seat, card_id, &def.face)
                        || self.may_play_land_with_mayhem(group))
                {
                    actions.push(PriorityAction::PlayLand { group_id: group.id });
                }
            }
        }
        actions
    }

    fn castable_hand_spells(&self, seat: usize) -> Vec<PriorityAction> {
        let mut actions = Vec::new();
        for group in &self.players[seat].hand.groups {
            if let ObjectKind::Card(ref card_id) = group.state.kind
                && let Some(def) = self.catalog.peek(card_id)
            {
                let faces_to_check = faces_castable_from_hand(def);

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
        actions
    }

    fn castable_spells_outside_hand(&self, seat: usize) -> Vec<PriorityAction> {
        let mut actions = Vec::new();
        for c in self.castable_outside_hand(seat) {
            let action = PriorityAction::CastSpell {
                group_id: c.group_id,
            };
            if !actions.contains(&action) && self.outside_hand_blocker(seat, &c).is_none() {
                actions.push(action);
            }
        }
        actions
    }

    /// The activated abilities of the player's permanents that can be activated now, and why
    /// the others cannot. Mana abilities are listed apart.
    fn battlefield_ability_choices(
        &self,
        seat: usize,
    ) -> (Vec<PriorityAction>, Vec<BlockedAbility>) {
        let mut actions = Vec::new();
        let mut blocked = Vec::new();
        let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
        let sorcery_time = main_phase && seat == self.active_player && self.stack.is_empty();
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
                    keyword,
                } = ab
                else {
                    continue;
                };

                let is_loyalty = costs.iter().any(|c| matches!(c, Cost::Loyalty(_)));
                if *is_mana_ability {
                    continue;
                }
                let costs = match self.ability_blocker(
                    seat,
                    group,
                    idx,
                    costs,
                    effects,
                    restrictions,
                    is_loyalty,
                    sorcery_time,
                    *keyword,
                ) {
                    Ok(costs) => costs,
                    Err(reason) => {
                        blocked.push(BlockedAbility {
                            group_id: group.id,
                            ability_index: idx,
                            reason,
                        });
                        continue;
                    }
                };
                actions.push(PriorityAction::ActivateAbility {
                    group_id: group.id,
                    ability_index: idx,
                    qty: activation_qty(&costs, group),
                    is_mana_ability: false,
                });
            }
        }
        (actions, blocked)
    }

    pub fn mana_ability_actions(&self, seat: usize) -> Vec<PriorityAction> {
        let mut actions = Vec::new();
        for group in &self.battlefield.groups {
            if self.effective_controller(group) == seat && self.has_card_def(&group.state.kind) {
                for (idx, ab) in self.abilities_in_play(group).iter().enumerate() {
                    if let Ability::Activated {
                        costs,
                        restrictions,
                        is_mana_ability: true,
                        keyword,
                        ..
                    } = ab
                        && !self.activation_prohibited(group, true)
                        && !self.is_used_up(seat, group, idx, restrictions, *keyword)
                        && self.activation_conditions_hold(seat, group.id, restrictions)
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
                                Cost::Mill(n) => {
                                    if !self.can_mill(seat, *n) {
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
                                Cost::ExertSelf => {}
                                Cost::PayPlayerCounters { kind, count } => {
                                    if !self.can_pay_player_counters_cost(seat, *kind, count) {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::RemoveCounters { counter, count } => {
                                    if !group.state.has_counters_to_remove(*counter, count) {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::CollectEvidence(_)
                                | Cost::Forage
                                | Cost::ExileOthersFromGraveyard(_)
                                | Cost::Blight(_)
                                | Cost::Champion { .. }
                                | Cost::Teamwork(_)
                                | Cost::PromiseGift(_)
                                | Cost::Craft { .. }
                                | Cost::ReturnToHand { .. }
                                | Cost::HandCard { .. }
                                | Cost::TapUntapped { .. }
                                | Cost::Waterbend(_)
                                | Cost::Optional { .. } => {
                                    if !self
                                        .can_pay_ability_keyword_cost(seat, group.id, cost, costs)
                                    {
                                        can_pay = false;
                                        break;
                                    }
                                }
                                Cost::Loyalty(_)
                                | Cost::Crew(_)
                                | Cost::Saddle(_)
                                | Cost::Station
                                | Cost::Morph(_)
                                | Cost::Mutate(_)
                                | Cost::Megamorph(_)
                                | Cost::Disguise(_)
                                | Cost::MayExileFromGraveyard { .. }
                                | Cost::Behold { .. }
                                | Cost::ExileSelfFromGraveyard
                                | Cost::DiscardSelf
                                | Cost::RevealSelfFromHand
                                | Cost::GenericMana(_)
                                | Cost::PerCounter { .. }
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

                    if !self.stack.is_empty() {
                        self.resolve_top_of_stack();
                        self.release_pins();
                        if let Some(go) = self.check_state_based_actions() {
                            self.end_game(go);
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
                        for p in &mut self.players {
                            p.mana_pool.empty_as_a_step_ends();
                        }

                        if let Some(offer) = self.offer_step_skip() {
                            self.pending_request = Some(offer);
                        } else {
                            self.go_to_next_step();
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
