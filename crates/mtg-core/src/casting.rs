use crate::catalog::CardDef;
use crate::decision::{Decision, DecisionError, DecisionRequest, FaceOption, PriorityAction};
use crate::facedown::FACE_DOWN_NAME;
use crate::game::{DecisionOutcome, Game, LogEvent, PendingActivation, PendingCast};
use crate::keyword_costs::{KeywordCostPayer, one_of_each};
use crate::keywords::Source;
use crate::mana_by_hand::SpellToPay;
use crate::mana_payment::{
    ManaSource, SourceMana, combine_mana_abilities, plan_payment, unpaid_part, without_pip,
};
use crate::mana_pool::ManaPool;
use crate::object::{
    AbilityKind, AbilityOnStack, Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice,
};
use crate::optional_costs::def_as_cast;
use crate::qty::Qty;
use crate::turn::Step;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::Ability;
use mtg_ir::KeywordId;
use mtg_ir::card_face::CardFace;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::cost::Cost;
use mtg_ir::filter::Filter;
use mtg_ir::keyword_action::KeywordAction;
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::{ChoiceMode, ManaProduction};
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use std::sync::Arc;

/// How paying the costs of an ability changed the status of its source.
#[derive(Clone, Copy)]
pub(crate) enum PaidStatus {
    Unchanged,
    Tapped,
    Untapped,
}

enum CastFaceStep {
    Ask(DecisionRequest),
    PlayedLand,
    Ready,
}

#[derive(Default)]
struct CostChanges {
    increases: ManaCost,
    reductions: ManaCost,
}

pub(crate) struct CostSacrifices<'a> {
    pub others: Vec<(GroupId, Qty)>,
    pub granter: bool,
    pub source: Option<(GroupId, &'a Qty)>,
}

#[derive(Clone, Debug)]
pub(crate) enum CostChoice {
    Settled,
    Asked(DecisionRequest),
}

pub(crate) fn check_sacrifice(
    choices: &[(GroupId, Qty)],
    options: &[(GroupId, Qty)],
    count: &Qty,
) -> Result<(), DecisionError> {
    let mut total = Qty::ZERO;
    for (place, (id, qty)) in choices.iter().enumerate() {
        let most = options
            .iter()
            .find(|(option, _)| option == id)
            .map(|(_, most)| most)
            .ok_or_else(|| {
                DecisionError::InvalidDecision(
                    "Chosen permanent not in sacrifice options".to_string(),
                )
            })?;
        if qty > most || choices[..place].iter().any(|(earlier, _)| earlier == id) {
            return Err(DecisionError::InvalidDecision(
                "Sacrificing more than available".to_string(),
            ));
        }
        total += qty;
    }
    if total != *count {
        return Err(DecisionError::InvalidDecision(
            "Sacrificed quantity does not match required count".to_string(),
        ));
    }
    Ok(())
}

impl Game {
    pub(crate) fn legal_mode_indices(
        &self,
        seat: usize,
        modes: &mtg_ir::mode::Modes,
        source: Option<Source>,
    ) -> Vec<usize> {
        modes
            .modes
            .iter()
            .enumerate()
            .filter(|(_, mode)| {
                let specs: Vec<TargetSpec> = mode.targets().cloned().collect();
                self.targets_choosable(seat, source, &specs)
            })
            .map(|(i, _)| i)
            .collect()
    }

    pub(crate) fn expand_target_slots(
        &self,
        seat: usize,
        specs: Vec<TargetSpec>,
    ) -> Vec<TargetSpec> {
        self.slots_by_opponent(seat, specs)
            .into_iter()
            .map(|(slot, _)| slot)
            .collect()
    }

    fn slots_by_opponent(&self, seat: usize, specs: Vec<TargetSpec>) -> Vec<(TargetSpec, bool)> {
        let mut slots: Vec<(TargetSpec, bool)> = Vec::new();
        let mut starts = Vec::new();
        for (place, spec) in TargetSpec::into_slots(specs).into_iter().enumerate() {
            starts.push(slots.len());
            let differs_from = match spec.differs_from as usize {
                0 => 0,
                earlier => slots.len() - starts[place.saturating_sub(earlier)],
            };
            let TargetFilter::PerOpponent(inner) = &spec.filter else {
                slots.push((spec.differs_from(differs_from), false));
                continue;
            };
            for opponent in (0..self.players.len()).filter(|other| *other != seat) {
                let filter = match &**inner {
                    TargetFilter::Permanent(f) => TargetFilter::Permanent(Filter::And(vec![
                        f.clone(),
                        Filter::ControlledByPlayer(opponent),
                    ])),
                    other => other.clone(),
                };
                let slot = TargetSpec {
                    up_to: spec.up_to,
                    ..TargetSpec::single(filter)
                };
                slots.push((slot, true));
            }
        }
        slots
    }

    /// The targets a player is asked for. "For each opponent" asks for none from an opponent who
    /// has no legal target (rule 601.2c).
    pub(crate) fn target_slots_to_ask(
        &self,
        seat: usize,
        specs: Vec<TargetSpec>,
        source: Source,
    ) -> Vec<TargetSpec> {
        self.slots_by_opponent(seat, specs)
            .into_iter()
            .map(|(mut slot, per_opponent)| {
                slot.up_to |= per_opponent
                    && self
                        .get_legal_target_choices(seat, &slot.filter, Some(source))
                        .is_empty();
                slot
            })
            .collect()
    }

    pub(crate) fn nothing_to_target(slots: &[TargetSpec], legal: &[Vec<TargetChoice>]) -> bool {
        slots
            .iter()
            .zip(legal)
            .all(|(slot, choices)| slot.up_to && choices.is_empty())
    }

    pub(crate) fn fill_target_slots(
        slots: &[TargetSpec],
        answer: &[TargetChoice],
    ) -> Vec<TargetChoice> {
        let mut targets = answer.to_vec();
        targets.resize(slots.len(), TargetChoice::Skipped);
        for group in TargetSpec::slot_groups(slots) {
            targets[group].sort_by_key(|target| !target.is_chosen());
        }
        targets
    }

    pub(crate) fn targets_choosable(
        &self,
        seat: usize,
        source: Option<Source>,
        specs: &[TargetSpec],
    ) -> bool {
        let asked: Vec<TargetSpec> = specs
            .iter()
            .filter(|spec| !matches!(spec.filter, TargetFilter::PerOpponent(_)))
            .cloned()
            .collect();
        let slots = self.expand_target_slots(seat, asked);
        if slots.iter().any(|slot| slot.differs_from > 0) {
            return self.targets_that_differ_exist(seat, source, &slots);
        }
        for group in TargetSpec::slot_groups(&slots) {
            let slot = &slots[group.start];
            if slot.up_to {
                continue;
            }
            let needed = group.len();
            let choices = self.get_legal_target_choices(seat, &slot.filter, source);
            if self.distinct_targets_available(&choices, needed) < needed {
                return false;
            }
        }
        true
    }

    fn differs_from_earlier(
        &self,
        slots: &[TargetSpec],
        targets: &[TargetChoice],
        index: usize,
    ) -> bool {
        let target = &targets[index];
        if !target.is_chosen() {
            return true;
        }
        let times = 1 + TargetSpec::slots_that_differ(slots, index)
            .filter(|earlier| targets[*earlier] == *target)
            .count();
        times
            <= match target {
                TargetChoice::Player(_) | TargetChoice::Skipped => 1,
                TargetChoice::Object(gid) => self.objects_in_pile(*gid, times).max(1),
            }
    }

    fn targets_that_differ_exist(
        &self,
        seat: usize,
        source: Option<Source>,
        slots: &[TargetSpec],
    ) -> bool {
        let choices: Vec<Vec<TargetChoice>> = slots
            .iter()
            .map(|slot| {
                let mut legal = self.get_legal_target_choices(seat, &slot.filter, source);
                legal.truncate(slots.len());
                legal
            })
            .collect();
        self.can_fill_slots(slots, &choices, &mut Vec::new())
    }

    fn can_fill_slots(
        &self,
        slots: &[TargetSpec],
        choices: &[Vec<TargetChoice>],
        chosen: &mut Vec<TargetChoice>,
    ) -> bool {
        let index = chosen.len();
        if slots[index..].iter().all(|slot| slot.up_to) {
            return true;
        }
        choices[index].iter().any(|choice| {
            chosen.push(*choice);
            let fits = self.differs_from_earlier(slots, chosen, index)
                && self.can_fill_slots(slots, choices, chosen);
            chosen.pop();
            fits
        })
    }

    pub(crate) fn distinct_targets_available(
        &self,
        choices: &[TargetChoice],
        needed: usize,
    ) -> usize {
        let mut total = 0usize;
        for choice in choices {
            total += match choice {
                TargetChoice::Player(_) | TargetChoice::Skipped => 1,
                TargetChoice::Object(gid) => self.objects_in_pile(*gid, needed),
            };
            if total >= needed {
                return total;
            }
        }
        total
    }

    pub(crate) fn objects_in_pile(&self, gid: GroupId, cap: usize) -> usize {
        let qty = self
            .battlefield
            .find(gid)
            .map(|g| g.qty.clone())
            .or_else(|| self.stack.find(gid).map(|g| g.qty.clone()))
            .or_else(|| self.exile.find(gid).map(|g| g.qty.clone()))
            .or_else(|| {
                self.players.iter().find_map(|p| {
                    p.graveyard
                        .find(gid)
                        .or_else(|| p.hand.find(gid))
                        .map(|g| g.qty.clone())
                })
            });
        match qty {
            Some(q) if q >= Qty::from(cap) => cap,
            Some(q) => q.to_string().parse::<usize>().unwrap_or(cap),
            None => 0,
        }
    }

    fn generic_reduction(&self, value: &Value, viewer: usize, source: GroupId) -> u32 {
        u32::try_from(self.eval_board_value(value, viewer, source).max(0)).unwrap_or(u32::MAX)
    }

    pub fn compute_spell_cost(
        &self,
        seat: usize,
        base_cost: &ManaCost,
        card_id: Option<&str>,
        x_val: u32,
        kicker_cost: Option<&ManaCost>,
    ) -> ManaCost {
        self.compute_spell_cost_for(seat, base_cost, card_id, x_val, kicker_cost, None)
    }

    pub fn compute_spell_cost_for(
        &self,
        seat: usize,
        base_cost: &ManaCost,
        card_id: Option<&str>,
        x_val: u32,
        kicker_cost: Option<&ManaCost>,
        targets: Option<&[TargetChoice]>,
    ) -> ManaCost {
        let cast_def = card_id.and_then(|id| self.catalog.peek(id));
        let cast_face = cast_def
            .as_ref()
            .zip(card_id)
            .map(|(def, id)| self.cast_face(def, id));
        let spell = card_id.zip(cast_face);
        self.compute_face_cost(seat, base_cost, spell, x_val, kicker_cost, targets)
    }

    pub(crate) fn compute_face_cost(
        &self,
        seat: usize,
        base_cost: &ManaCost,
        spell: Option<(&str, &mtg_ir::card_face::CardFace)>,
        x_val: u32,
        kicker_cost: Option<&ManaCost>,
        targets: Option<&[TargetChoice]>,
    ) -> ManaCost {
        let mut total = base_cost.apply_x(x_val);
        if let Some(kc) = kicker_cost {
            total = total.add(kc);
        }

        let mut changes = CostChanges::default();
        self.add_effect_cost_changes(&mut changes, seat, spell, targets);
        if let Some((id, face)) = spell {
            self.add_own_cost_changes(&mut changes, face, seat, targets);
            changes.reductions.generic += self.affinity_reduction(seat, id, face);
            changes.reductions.generic += self.undaunted_reduction(seat, id, face);
        }
        self.add_battlefield_cost_changes(&mut changes, seat, spell, x_val, targets);

        total = total.add(&changes.increases);
        total = total.reduce(&changes.reductions);
        if let Some((id, face)) = spell
            && self.spends_mana_as_any_type(seat, id, face, x_val)
        {
            total = total.payable_with_any_type();
        }
        total
    }

    fn add_effect_cost_changes(
        &self,
        changes: &mut CostChanges,
        seat: usize,
        spell: Option<(&str, &mtg_ir::card_face::CardFace)>,
        targets: Option<&[TargetChoice]>,
    ) {
        let card_id = spell.map_or("", |(card_id, _)| card_id);
        let mut state = ObjectState::new_card(card_id, PlayerId(seat));
        state.bestowed = spell.is_some_and(|(card_id, face)| {
            self.catalog
                .peek(card_id)
                .is_some_and(|def| def.is_bestowed_face(face))
        });
        let spell = state;
        for rec in &self.continuous_effects {
            if let Some(ref cond) = rec.condition
                && !self.cost_condition_holds(cond, rec.controller, targets)
            {
                continue;
            }
            match &rec.filter {
                crate::continuous::EffectFilter::Matching(filter) => {
                    if !self.state_matches_filter(&spell, filter, Some(rec.source), seat) {
                        continue;
                    }
                }
                crate::continuous::EffectFilter::AppliedObjects => continue,
            }
            match &rec.modification {
                ContinuousModification::CostIncrease(mc) => {
                    changes.increases = changes.increases.add(mc);
                }
                ContinuousModification::CostReduction(mc) => {
                    changes.reductions = changes.reductions.add(mc);
                }
                ContinuousModification::CostReductionGeneric(value) => {
                    changes.reductions.generic +=
                        self.generic_reduction(value, rec.controller, rec.source);
                }
                _ => {}
            }
        }
    }

    fn add_own_cost_changes(
        &self,
        changes: &mut CostChanges,
        face: &mtg_ir::card_face::CardFace,
        seat: usize,
        targets: Option<&[TargetChoice]>,
    ) {
        for (ab_idx, ab) in face.abilities.iter().enumerate() {
            let Ability::Static(sa) = ab else {
                continue;
            };
            if !matches!(sa.filter, Filter::SelfRef) {
                continue;
            }
            if let Some(ref cond) = sa.condition
                && !self.cost_condition_holds(cond, seat, targets)
            {
                continue;
            }
            let mut applied = false;
            for m in &sa.modifications {
                match m {
                    ContinuousModification::CostIncrease(mc) => {
                        changes.increases = changes.increases.add(mc);
                        applied = true;
                    }
                    ContinuousModification::CostReduction(mc) => {
                        changes.reductions = changes.reductions.add(mc);
                        applied = true;
                    }
                    ContinuousModification::CostReductionGeneric(value) => {
                        let amt = self.generic_reduction(value, seat, GroupId(0));
                        changes.reductions.generic += amt;
                        if amt > 0 {
                            applied = true;
                        }
                    }
                    _ => {}
                }
            }
            if applied
                && self.activity.is_some()
                && let Some(pending) = self.pending_cast.as_ref()
                && let Some(group) = self.players[seat].hand.find(pending.spell_group_id)
            {
                self.record_static_rule_hit_by_state(&group.state, ab_idx);
            }
        }
    }

    fn add_battlefield_cost_changes(
        &self,
        changes: &mut CostChanges,
        seat: usize,
        spell: Option<(&str, &mtg_ir::card_face::CardFace)>,
        x_val: u32,
        targets: Option<&[TargetChoice]>,
    ) {
        for g in &self.battlefield.groups {
            if !self.has_card_def(&g.state.kind) {
                continue;
            }
            let ctrl = self.effective_controller(g);
            let copies = g.copies() as u32;
            for (ab_idx, ab) in self.abilities_in_play(g).iter().enumerate() {
                let Ability::Static(sa) = ab else {
                    continue;
                };
                if let Some(ref cond) = sa.condition
                    && !self.cost_condition_holds(cond, ctrl, targets)
                {
                    continue;
                }
                let applies = match spell {
                    Some((id, face)) if !matches!(sa.filter, Filter::SelfRef) => self
                        .spell_matches(
                            id,
                            &sa.filter,
                            face,
                            &face.colors(),
                            ctrl == seat,
                            x_val,
                            g.state.chosen.as_ref(),
                        ),
                    _ => true,
                };
                if !applies {
                    continue;
                }
                let mut applied = false;
                for m in &sa.modifications {
                    match m {
                        ContinuousModification::CostIncrease(mc) => {
                            changes.increases = changes.increases.add(&mc.times(copies));
                            applied = true;
                        }
                        ContinuousModification::CostReduction(mc) if ctrl == seat => {
                            changes.reductions = changes.reductions.add(&mc.times(copies));
                            applied = true;
                        }
                        ContinuousModification::CostReductionGeneric(value) if ctrl == seat => {
                            let each = self.generic_reduction(value, ctrl, g.id);
                            changes.reductions.generic = changes
                                .reductions
                                .generic
                                .saturating_add(each.saturating_mul(copies));
                            if each > 0 {
                                applied = true;
                            }
                        }
                        _ => {}
                    }
                }
                if applied && self.activity.is_some() {
                    self.record_static_rule_hit_by_group(g.id, ab_idx);
                }
            }
        }
    }

    fn cost_condition_holds(
        &self,
        cond: &mtg_ir::Condition,
        controller: usize,
        targets: Option<&[TargetChoice]>,
    ) -> bool {
        match cond {
            mtg_ir::Condition::TargetsMatch(filter) => match targets {
                Some(chosen) => chosen.iter().any(|t| match t {
                    TargetChoice::Object(gid) => self
                        .battlefield
                        .find(*gid)
                        .is_some_and(|g| self.matches_filter_static(g, filter, controller)),
                    TargetChoice::Player(_) | TargetChoice::Skipped => false,
                }),
                None => self
                    .battlefield
                    .groups
                    .iter()
                    .any(|g| self.matches_filter_static(g, filter, controller)),
            },
            other => self.eval_condition(other, controller),
        }
    }

    fn spell_base_cost(
        &self,
        def: &crate::catalog::CardDef,
        active_face: &mtg_ir::card_face::CardFace,
        pending: &PendingCast,
    ) -> ManaCost {
        if pending.free {
            ManaCost::default()
        } else if let Some(cast) = &pending.keyword_cast {
            self.keyword_mana(pending.seat, cast.keyword, cast.mana())
        } else if let Some(ref alt) = pending.alternative_cost {
            alt.clone()
        } else if pending.is_fused && def.faces.len() >= 2 {
            match (&def.faces[0].mana_cost, &def.faces[1].mana_cost) {
                (Some(l), Some(r)) => l.add(r),
                (Some(l), None) => l.clone(),
                (None, Some(r)) => r.clone(),
                (None, None) => ManaCost::default(),
            }
        } else if pending.is_prototyped && def.faces.len() >= 2 {
            def.faces[1].mana_cost.clone().unwrap_or_default()
        } else {
            active_face.mana_cost.clone().unwrap_or_default()
        }
    }

    fn cast_face<'a>(
        &self,
        def: &'a crate::catalog::CardDef,
        card_id: &str,
    ) -> &'a mtg_ir::card_face::CardFace {
        self.pending_cast
            .as_ref()
            .and_then(|p| self.pending_cast_spell_state(p))
            .filter(|state| matches!(&state.kind, ObjectKind::Card(id) if id == card_id))
            .map_or(&def.face, |state| def.seen_face(&state))
    }

    fn price_face_options(&mut self, options: &mut [crate::decision::FaceOption]) {
        let Some(saved) = self.pending_cast.clone() else {
            return;
        };
        for opt in options.iter_mut().filter(|o| !o.is_land) {
            let mut form = saved.clone();
            form.face_index = Some(opt.face_index);
            form.is_fused = opt.is_fused;
            form.is_prototyped = opt.is_prototyped;
            form.face_down = opt.is_face_down;
            form.mutate = opt.is_mutate;
            form.keyword_cast = opt.keyword_cast.clone();
            if opt.is_alternative {
                form.alternative_cost = opt.mana_cost.clone();
            }
            self.pending_cast = Some(form);
            opt.cost_now = self
                .pending_cast
                .as_ref()
                .and_then(|p| self.pending_spell_cost(p, 0));
            opt.unaffordable = !saved.free
                && !opt
                    .cost_now
                    .as_ref()
                    .zip(self.pending_cast.as_ref())
                    .is_some_and(|(cost, form)| {
                        form.must_sacrifice_to_emerge() || self.can_afford_pending(form, cost)
                    });
        }
        self.pending_cast = Some(saved);
    }

    pub(crate) fn pending_spell_cost(&self, pending: &PendingCast, x: u32) -> Option<ManaCost> {
        let seat = pending.seat;
        let group_id = pending.spell_group_id;
        let player = &self.players[seat];
        let group = if pending.from_graveyard {
            player.graveyard.find(group_id)
        } else {
            self.exile
                .find(group_id)
                .or_else(|| self.command.find(group_id))
                .or_else(|| player.hand.find(group_id))
                .or_else(|| player.library.find(group_id))
        }?;
        let ObjectKind::Card(card_id) = &group.state.kind else {
            return None;
        };
        let def = self.catalog.peek(card_id)?;
        let active_face = if pending.face_down {
            crate::facedown::face_down_face()
        } else if pending.is_fused && def.faces.len() >= 2 {
            &def.face
        } else {
            def.face_to_cast(
                pending.face_index.unwrap_or(0),
                pending.keyword_cast.as_ref(),
            )
        };
        let base = self
            .spell_base_cost(def, active_face, pending)
            .add(&self.commander_tax_cost(group_id));
        let mut kicker = self.optional_mana(pending).apply_x(x);
        if let Some(extra) = active_face
            .modal_modes()
            .and_then(|modes| Self::chosen_mode_costs(modes, &pending.chosen_modes))
        {
            kicker = kicker.add(&extra);
        }
        let kicker = Some(kicker);
        let cost = self.compute_face_cost(
            seat,
            &base,
            Some((card_id, active_face)),
            x,
            kicker.as_ref(),
            None,
        );
        let cost = self.less_the_bargain(pending, active_face, cost);
        let cost = self.less_the_harmonized(pending, cost);
        Some(self.less_the_sacrifice(pending, cost))
    }

    pub fn max_affordable_x(&self) -> Option<u32> {
        let Some(DecisionRequest::ChooseX { seat, .. }) = &self.pending_request else {
            return None;
        };
        let seat = *seat;
        let pending = self.pending_cast.as_ref()?;
        let cost_for = |x: u32| -> Option<ManaCost> {
            if let Some(activation) = &pending.activation {
                let Ability::Activated { costs, .. } = &activation.ability else {
                    return None;
                };
                let mut total = ManaCost::default();
                for cost in costs {
                    if let Cost::Mana(mc) = cost {
                        total = total.add(&mc.apply_x(x));
                    }
                }
                return Some(total);
            }
            self.pending_spell_cost(pending, x)
        };
        let state = self.pending_cast_spell_state(pending);
        let spell = state.as_ref().map(|state| SpellToPay {
            card: pending.spell_group_id,
            state,
        });
        let affordable = |x: u32| cost_for(x).is_some_and(|c| self.can_afford_for(seat, &c, spell));
        if !affordable(0) {
            return Some(0);
        }
        let mut low = 0u32;
        let mut high = 1u32;
        while high <= 4096 && affordable(high) {
            low = high;
            high = high.saturating_mul(2);
        }
        if high > 4096 {
            return Some(low);
        }
        while high - low > 1 {
            let mid = low + (high - low) / 2;
            if affordable(mid) {
                low = mid;
            } else {
                high = mid;
            }
        }
        Some(low)
    }

    fn finish_pending_activation(
        &mut self,
        seat: usize,
        targets: Vec<TargetChoice>,
    ) -> Result<DecisionOutcome, DecisionError> {
        let Some(activation) = self
            .pending_cast
            .as_ref()
            .and_then(|pending| pending.activation.as_ref())
        else {
            return Err(DecisionError::InvalidDecision(
                "No ability is being activated".to_string(),
            ));
        };
        if activation.source_snapshot.zone != ZoneId::Battlefield {
            return self.finish_zone_activation(seat, targets);
        }
        let (source, index, qty) = (
            activation.source_group_id,
            activation.ability_index,
            activation.qty.clone(),
        );
        self.finish_activation(seat, source, index, qty, targets)
    }

    pub(crate) fn advance_cast(&mut self, seat: usize) -> Result<DecisionOutcome, DecisionError> {
        let (has_activation, group_id, from_graveyard, face_chosen) = {
            let pending = self
                .pending_cast
                .as_ref()
                .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;
            (
                pending.activation.is_some(),
                pending.spell_group_id,
                pending.from_graveyard,
                pending.face_index.is_some(),
            )
        };
        if self
            .pending_cast
            .as_ref()
            .is_some_and(|pending| pending.action.is_some())
        {
            return self.advance_paid_action(seat);
        }
        if has_activation {
            return self.advance_activation_cast(seat);
        }

        let (card_id, group_owner) = self.find_cast_spell_info(seat, group_id, from_graveyard)?;
        let catalog = Arc::clone(&self.catalog);
        let def = catalog
            .peek(&card_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

        if !face_chosen {
            match self.resolve_cast_face(seat, group_id, from_graveyard, def)? {
                CastFaceStep::Ask(req) => return Ok(DecisionOutcome::Ask(req)),
                CastFaceStep::PlayedLand => return Ok(DecisionOutcome::Handled),
                CastFaceStep::Ready => {}
            }
        }

        let pending = self
            .pending_cast
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;
        let cancellable = self.cast_can_be_taken_back();
        let printed_face = Self::cast_active_face(def, pending);
        let asker = Self::cast_asker(def, printed_face, pending);
        if let Some(req) = self.emerge_request(pending, asker, cancellable) {
            return Ok(DecisionOutcome::Ask(req));
        }
        let asker = Self::cast_asker(def, printed_face, pending);
        if let Some(req) = self.harmonize_request(pending, asker) {
            return Ok(DecisionOutcome::Ask(req));
        }
        let asker = Self::cast_asker(def, printed_face, pending);
        if let Some(req) = self.optional_costs_request(pending, printed_face, asker, cancellable) {
            return Ok(DecisionOutcome::Ask(req));
        }
        let asker = Self::cast_asker(def, printed_face, pending);
        if let Some(req) = self.gift_request(pending, asker, cancellable) {
            return Ok(DecisionOutcome::Ask(req));
        }
        let asker = Self::cast_asker(def, printed_face, pending);
        if let Some(req) = self.offering_request(pending, printed_face, asker, cancellable) {
            return Ok(DecisionOutcome::Ask(req));
        }
        let asker = Self::cast_asker(def, printed_face, pending);
        if let Some(req) = self.splice_request(pending, &card_id, printed_face, asker, cancellable)
        {
            return Ok(DecisionOutcome::Ask(req));
        }
        let all_modes = printed_face
            .modal_modes()
            .filter(|_| pending.was_entwined() && !pending.modes_chosen)
            .map(|modes| (0..modes.modes.len()).collect());
        if let Some((modes, pending)) = all_modes.zip(self.pending_cast.as_mut()) {
            pending.chosen_modes = modes;
            pending.modes_chosen = true;
        }
        let pending = self
            .pending_cast
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;
        let spliced = self.spliced_text(pending.spliced.as_deref().unwrap_or_default());
        let def_as_cast = def_as_cast(
            def,
            pending.optional.as_deref().unwrap_or_default(),
            pending.keyword_cast.as_ref().map(|cast| cast.keyword),
            &spliced,
        );
        let def = def_as_cast.as_ref();
        let active_face = Self::cast_active_face(def, pending);
        if let Some(req) =
            self.spell_mode_request(seat, group_id, pending, active_face, cancellable)
        {
            return Ok(DecisionOutcome::Ask(req));
        }
        if let Some(req) =
            self.spell_x_request(seat, group_id, pending, def, active_face, cancellable)
        {
            return Ok(DecisionOutcome::Ask(req));
        }

        let targets = self.spell_target_specs(seat, group_owner, pending, def, active_face);
        if let Some(req) =
            self.spell_targets_request(seat, group_id, def, active_face, &targets, cancellable)
        {
            return Ok(DecisionOutcome::Ask(req));
        }
        let pending = self
            .pending_cast
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;
        if !targets.is_empty()
            && let Some(req) = self.spell_division_request(seat, pending, def, active_face)
        {
            return Ok(DecisionOutcome::Ask(req));
        }
        if let Some(req) =
            self.spell_sacrifice_request(seat, group_id, pending, def, active_face, cancellable)?
        {
            return Ok(DecisionOutcome::Ask(req));
        }
        if let Some(req) =
            self.spell_exile_cost_request(seat, group_id, pending, def, active_face, cancellable)
        {
            return Ok(DecisionOutcome::Ask(req));
        }
        if let Some(req) =
            self.spell_behold_request(seat, group_id, pending, def, active_face, cancellable)
        {
            return Ok(DecisionOutcome::Ask(req));
        }

        if let Some(req) = self.kicker_sticker_request(seat, group_owner) {
            return Ok(DecisionOutcome::Ask(req));
        }
        let pending = self
            .pending_cast
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;
        let asker = Self::cast_asker(def, active_face, pending);
        self.set_pending_spell_cost(seat, group_id, &card_id, def, active_face);
        let mut queued: Vec<Cost> = crate::keyword_costs::spell_cost(&active_face.additional_costs)
            .cloned()
            .into_iter()
            .collect();
        queued.extend(
            self.pending_cast
                .iter()
                .flat_map(PendingCast::chosen_queued_costs),
        );
        let question = self.settle_cast_keyword_cost(
            &queued,
            &KeywordCostPayer {
                seat,
                source: Some(group_id),
                asking: group_id,
                spends_source: false,
                other_mana: self
                    .pending_cast
                    .as_ref()
                    .map(|p| p.cost.clone())
                    .unwrap_or_default(),
                cancellable,
                asker: &asker,
            },
        )?;
        if let Some(request) = question {
            return Ok(DecisionOutcome::Ask(request));
        }
        self.tap_to_harmonize();
        self.set_pending_spell_cost(seat, group_id, &card_id, def, active_face);
        let asker = self
            .pending_cast
            .as_ref()
            .map(|pending| Self::cast_asker(def, active_face, pending))
            .unwrap_or_default();
        if let Some(request) = self.delve_request(seat, asker, cancellable) {
            return Ok(DecisionOutcome::Ask(request));
        }
        let asker = self
            .pending_cast
            .as_ref()
            .map(|pending| Self::cast_asker(def, active_face, pending))
            .unwrap_or_default();
        if let Some(request) = self.assist_request(seat, asker, cancellable) {
            return Ok(DecisionOutcome::Ask(request));
        }
        self.continue_payment()
    }

    fn advance_activation_cast(&mut self, seat: usize) -> Result<DecisionOutcome, DecisionError> {
        if let Some(req) = self.activation_mode_request(seat) {
            return Ok(DecisionOutcome::Ask(req));
        }
        if let Some(req) = self.activation_x_request(seat) {
            return Ok(DecisionOutcome::Ask(req));
        }
        if let Some(req) = self.activation_targets_request(seat) {
            return Ok(DecisionOutcome::Ask(req));
        }
        let targets = self
            .pending_cast
            .as_ref()
            .map(|p| p.chosen_targets.clone())
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;
        self.finish_pending_activation(seat, targets)
    }

    fn activation_mode_request(&self, seat: usize) -> Option<DecisionRequest> {
        let pending = self.pending_cast.as_ref()?;
        let activation = pending.activation.as_ref()?;
        let modes = activation.ability.modal_modes()?;
        if pending.modes_chosen {
            return None;
        }
        let (_, max_m) = modes.min_max_for(false);
        (max_m > 0).then(|| {
            self.mode_request(
                seat,
                pending.spell_group_id,
                modes,
                false,
                true,
                Some(Source::ability_of(pending.spell_group_id)),
            )
        })
    }

    fn activation_x_request(&self, seat: usize) -> Option<DecisionRequest> {
        let pending = self.pending_cast.as_ref()?;
        let activation = pending.activation.as_ref()?;
        if !activation.ability.has_x() || pending.x_value.is_some() {
            return None;
        }
        let asker = self.ability_asker(
            activation.source_snapshot.old_group_id,
            &activation.source_snapshot.state,
            &activation.ability,
            &pending.chosen_modes,
        );
        Some(DecisionRequest::ChooseX {
            seat,
            spell_group_id: pending.spell_group_id,
            min: Qty::ZERO,
            max: None,
            cancellable: true,
            source_name: asker.source_name,
            text: asker.text,
            pays_life: false,
            assists: None,
        })
    }

    fn activation_targets_request(&mut self, seat: usize) -> Option<DecisionRequest> {
        let (spell_group_id, targets, asker) = {
            let pending = self.pending_cast.as_ref()?;
            let activation = pending.activation.as_ref()?;
            let targets = self.target_slots_to_ask(
                seat,
                activation.ability.targets_for_modes(&pending.chosen_modes),
                Source::ability_of(pending.spell_group_id),
            );
            if pending.targets_chosen
                || targets.is_empty()
                || pending.chosen_targets.len() >= targets.len()
            {
                return None;
            }
            let asker = self.ability_asker(
                activation.source_snapshot.old_group_id,
                &activation.source_snapshot.state,
                &activation.ability,
                &pending.chosen_modes,
            );
            (pending.spell_group_id, targets, asker)
        };
        let mut legal_choices = Vec::new();
        for spec in &targets {
            legal_choices.push(self.get_legal_target_choices(
                seat,
                &spec.filter,
                Some(Source::ability_of(spell_group_id)),
            ));
        }
        if Self::nothing_to_target(&targets, &legal_choices) {
            return None;
        }
        Some(self.targets_request(
            seat,
            spell_group_id,
            targets,
            legal_choices,
            true,
            crate::target_choice::Asker {
                source_name: asker.source_name,
                text: asker.text,
            },
        ))
    }

    pub(crate) fn find_pending_spell_group(
        &self,
        seat: usize,
        group_id: GroupId,
        from_graveyard: bool,
    ) -> Option<&Group> {
        if from_graveyard {
            self.players[seat].graveyard.find(group_id)
        } else {
            self.exile
                .find(group_id)
                .or_else(|| self.command.find(group_id))
                .or_else(|| self.players[seat].hand.find(group_id))
                .or_else(|| self.players[seat].library.find(group_id))
        }
    }

    pub(crate) fn find_cast_spell_info(
        &self,
        seat: usize,
        group_id: GroupId,
        from_graveyard: bool,
    ) -> Result<(String, usize), DecisionError> {
        let group = self
            .find_pending_spell_group(seat, group_id, from_graveyard)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        let card_id = match &group.state.kind {
            ObjectKind::Card(id) => id.clone(),
            _ => {
                return Err(DecisionError::InvalidDecision(
                    "Token cannot be cast".to_string(),
                ));
            }
        };
        Ok((card_id, group.state.owner.0))
    }

    fn resolve_cast_face(
        &mut self,
        seat: usize,
        group_id: GroupId,
        from_graveyard: bool,
        def: &CardDef,
    ) -> Result<CastFaceStep, DecisionError> {
        let group = self
            .find_pending_spell_group(seat, group_id, from_graveyard)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        let options = self.legal_cast_face_options(seat, group_id, from_graveyard, group, def);
        if options.len() > 1 {
            let mut options = options;
            self.price_face_options(&mut options);
            return Ok(CastFaceStep::Ask(DecisionRequest::ChooseFace {
                seat,
                spell_group_id: group_id,
                options,
                cancellable: self.cast_can_be_taken_back(),
            }));
        }
        let Some(opt) = options.first() else {
            return Err(DecisionError::InvalidDecision(
                "No legal face to cast or play".to_string(),
            ));
        };
        self.apply_single_cast_face(seat, group_id, opt)
    }

    fn legal_cast_face_options(
        &self,
        seat: usize,
        group_id: GroupId,
        from_graveyard: bool,
        group: &Group,
        def: &CardDef,
    ) -> Vec<FaceOption> {
        let mut options = crate::multiface::available_face_options(
            def,
            seat,
            from_graveyard,
            group.state.on_an_adventure,
        );
        if group.state.prepare_copy && def.faces.len() > 1 {
            let spell = &def.faces[1];
            options = vec![FaceOption {
                face_index: 1,
                name: spell.name.clone(),
                mana_cost: spell.mana_cost.clone(),
                is_land: false,
                is_fused: false,
                is_prototyped: false,
                keyword_cast: None,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
                unaffordable: false,
            }];
        }
        let options = self.keyword_cast_options(seat, from_graveyard, group, def, options);
        let resolving = self.pending_resolution.is_some();
        let free_cast = self.pending_cast.as_ref().filter(|pending| pending.free);
        options
            .into_iter()
            .filter(|opt| !(resolving && opt.is_land))
            .filter(|opt| free_cast.is_none_or(|cast| self.can_cast_face_free(cast, def, opt)))
            .filter_map(|mut opt| {
                if let Some(ref alt) = group.state.may_cast_alt_cost
                    && free_cast.is_none()
                {
                    if opt.is_land {
                        return None;
                    }
                    opt.mana_cost = Some(alt.clone());
                    opt.is_alternative = true;
                }
                self.is_legal_cast_face_option(seat, group_id, group, def, &opt)
                    .then_some(opt)
            })
            .collect()
    }

    fn keyword_cast_options(
        &self,
        seat: usize,
        from_graveyard: bool,
        group: &Group,
        def: &CardDef,
        options: Vec<FaceOption>,
    ) -> Vec<FaceOption> {
        let chosen = self
            .pending_cast
            .as_ref()
            .and_then(|pending| pending.keyword_cast.clone());
        let foretold = self.may_cast_foretold(seat, group) || self.may_cast_plotted(seat, group);
        if chosen.is_none() && !from_graveyard && !foretold {
            return self.with_alternative_casts(seat, from_graveyard, group, def, options);
        }
        if self
            .pending_cast
            .as_ref()
            .is_some_and(|pending| pending.free)
        {
            return options;
        }
        let casts_of = |face: &CardFace| match &chosen {
            Some(cast) => vec![cast.clone()],
            None if foretold => {
                let mut casts = self.foretold_casts(seat, group, face);
                casts.extend(self.plotted_casts(seat, group, face));
                casts
            }
            None => self.graveyard_keyword_casts(seat, group, face),
        };
        let permitted = (from_graveyard
            && self.may_cast_from_graveyard_without_flashback(seat, group, def))
        .then(|| {
            let options = options
                .iter()
                .filter(|opt| {
                    !crate::keywords::aftermath::has_aftermath(
                        def.faces.get(opt.face_index).unwrap_or(&def.face),
                    )
                })
                .cloned()
                .collect();
            self.with_alternative_casts(seat, from_graveyard, group, def, options)
        });
        if options
            .iter()
            .all(|opt| casts_of(def.faces.get(opt.face_index).unwrap_or(&def.face)).is_empty())
        {
            return permitted.unwrap_or(options);
        }
        let with_keyword: Vec<FaceOption> = options
            .iter()
            .filter(|opt| {
                !(opt.is_land
                    || opt.is_fused
                    || opt.is_prototyped
                    || opt.is_alternative
                    || opt.is_face_down
                    || opt.is_mutate)
            })
            .flat_map(|opt| {
                casts_of(def.faces.get(opt.face_index).unwrap_or(&def.face))
                    .into_iter()
                    .map(|cast| crate::keywords::disturb::as_option(opt, cast, def))
            })
            .filter(|opt| self.can_pay_keyword_option(seat, from_graveyard, group.id, opt))
            .collect();
        if let Some(mut permitted) = permitted {
            for opt in with_keyword {
                if !permitted.contains(&opt) {
                    permitted.push(opt);
                }
            }
            permitted
        } else if foretold && group.state.may_cast_by == Some(seat) {
            options.into_iter().chain(with_keyword).collect()
        } else {
            with_keyword
        }
    }

    pub(crate) fn can_pay_keyword_option(
        &self,
        seat: usize,
        from_graveyard: bool,
        card: GroupId,
        opt: &FaceOption,
    ) -> bool {
        let form = PendingCast {
            from_graveyard,
            face_index: Some(opt.face_index),
            keyword_cast: opt.keyword_cast.clone(),
            ..PendingCast::new(seat, card)
        };
        if form.must_sacrifice_to_emerge() {
            return !self.permanents_to_emerge_from(&form).is_empty();
        }
        match &opt.keyword_cast {
            Some(cast) => {
                self.can_pay_keyword_form(&form, cast)
                    || !self.creatures_to_harmonize(&form).is_empty()
            }
            None => self
                .pending_spell_cost(&form, 0)
                .is_some_and(|cost| self.can_afford_pending(&form, &cost)),
        }
    }

    pub(crate) fn can_pay_keyword_form(
        &self,
        form: &PendingCast,
        cast: &crate::card_abilities::KeywordCast,
    ) -> bool {
        self.pending_spell_cost(form, 0)
            .is_some_and(|cost| self.can_afford_pending(form, &cost))
            && self.can_pay_keyword_cast(form.seat, form.spell_group_id, cast)
    }

    fn can_choose_modes_and_targets(&self, seat: usize, card: GroupId, face: &CardFace) -> bool {
        match face.modal_modes() {
            Some(modes) => {
                let legal = self.legal_mode_indices(seat, modes, Some(Source::spell(card, face)));
                legal.len() >= modes.min_max().0
            }
            None => self.spell_targets_choosable(seat, card, face, None),
        }
    }

    fn can_cast_face_free(&self, cast: &PendingCast, def: &CardDef, opt: &FaceOption) -> bool {
        if opt.is_land
            || opt.is_alternative
            || opt.is_face_down
            || opt.is_mutate
            || cast.keyword_cast.is_none() && opt.keyword_cast.is_some()
        {
            return false;
        }
        let form = PendingCast {
            face_index: Some(opt.face_index),
            is_fused: opt.is_fused,
            is_prototyped: opt.is_prototyped,
            ..cast.clone()
        };
        let face = Self::cast_active_face(def, &form);
        let mana_value = face.mana_cost.as_ref().map_or(0, ManaCost::mana_value);
        if cast.max_mana_value.is_some_and(|max| mana_value > max)
            || !self.can_choose_modes_and_targets(cast.seat, cast.spell_group_id, face)
        {
            return false;
        }
        let cost = self.compute_spell_cost_for(
            cast.seat,
            &self.commander_tax_cost(cast.spell_group_id),
            Some(&def.card_id),
            0,
            None,
            None,
        );
        self.can_afford_spell(cast.seat, &cost, cast.spell_group_id, &def.card_id)
            && self.can_pay_spell_keyword_cost(cast.seat, cast.spell_group_id, face, &cost)
            && face.additional_costs.iter().all(|c| match c {
                Cost::Sacrifice { filter, count } => {
                    self.can_pay_sacrifice(cast.seat, cast.spell_group_id, filter, count)
                }
                _ => true,
            })
    }

    pub(crate) fn has_legal_cast_face(&self, seat: usize, card: GroupId) -> bool {
        self.find_pending_spell_group(seat, card, false)
            .and_then(|group| Some((group, self.get_card_def(&group.state.kind)?)))
            .is_some_and(|(group, def)| {
                !self
                    .legal_cast_face_options(seat, card, false, group, &def)
                    .is_empty()
            })
    }

    fn is_legal_cast_face_option(
        &self,
        seat: usize,
        group_id: GroupId,
        group: &Group,
        def: &CardDef,
        opt: &FaceOption,
    ) -> bool {
        let face_down_exile = group.state.face_down
            && group.state.may_cast_by != Some(seat)
            && self.pending_cast.as_ref().is_none_or(|cast| !cast.free)
            && !self.may_cast_foretold(seat, group)
            && self.exile.find(group_id).is_some();
        if face_down_exile {
            let allowed = if opt.is_face_down {
                self.may_cast_from_face_down_exile(
                    seat,
                    &def.card_id,
                    crate::facedown::face_down_face(),
                )
            } else if opt.is_fused {
                self.may_cast_from_face_down_exile(seat, &def.card_id, &def.face)
            } else {
                let face = def.faces.get(opt.face_index).unwrap_or(&def.face);
                self.may_cast_from_face_down_exile(seat, &def.card_id, face)
            };
            if !allowed {
                return false;
            }
        }
        if opt.is_mutate {
            return !self
                .get_legal_target_choices(
                    seat,
                    &Self::mutate_target_spec(group.state.owner.0).filter,
                    Some(Source::object(group.id)),
                )
                .is_empty();
        }
        if def.layout == mtg_ir::CardLayout::ModalDfc {
            return self.is_legal_modal_dfc_face_option(seat, group, def, opt);
        }
        if opt.is_face_down {
            let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
            let is_active = seat == self.active_player;
            let stack_empty = self.stack.is_empty();
            let permissions =
                self.cast_permissions(seat, &def.card_id, crate::facedown::face_down_face());
            return !permissions.prohibited
                && (self.pending_resolution.is_some()
                    || permissions.as_though_flash
                    || (main_phase && is_active && stack_empty));
        }
        let faces: Vec<&CardFace> = if opt.is_fused {
            def.faces.iter().collect()
        } else {
            vec![def.face_to_cast(opt.face_index, opt.keyword_cast.as_ref())]
        };
        if def.bestowed_face.is_some() && !self.bestow_choice_is_castable(seat, group.id, def, opt)
        {
            return false;
        }
        let cast_for = opt.keyword_cast.as_ref().map(|cast| cast.keyword);
        let has_timing = self.pending_resolution.is_some()
            || self.pending_cast.as_ref().is_some_and(|cast| cast.free)
            || cast_for.is_some_and(crate::alternative_casts::is_cast_at_any_time)
            || faces.iter().any(|face| {
                let permissions = self.cast_permissions(seat, &def.card_id, face);
                self.spell_has_timing(seat, face, permissions.as_though_flash)
                    || !self.permanents_to_offer(seat, group_id, face).is_empty()
            });
        has_timing
            && faces.iter().all(|face| {
                self.can_pay_additional_costs(seat, group.id, face)
                    && (face.modal_modes().is_some()
                        || self.spell_targets_choosable(seat, group.id, face, cast_for))
            })
    }

    fn is_legal_modal_dfc_face_option(
        &self,
        seat: usize,
        group: &Group,
        def: &CardDef,
        opt: &FaceOption,
    ) -> bool {
        let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
        let is_active = seat == self.active_player;
        let stack_empty = self.stack.is_empty();
        if opt.is_land {
            return self.players[seat].hand.find(group.id).is_some()
                && main_phase
                && is_active
                && stack_empty
                && self.lands_played_this_turn < self.land_plays_allowed(seat);
        }
        let face = def.faces.get(opt.face_index).unwrap_or(&def.face);
        let is_instant = face.is_instant() || face.has_flash();
        if !(is_instant
            || self.pending_resolution.is_some()
            || (main_phase && is_active && stack_empty))
        {
            return false;
        }
        let card_id = &def.card_id;
        let free = self.pending_cast.as_ref().is_some_and(|cast| cast.free);
        let tax = self.commander_tax_cost(group.id);
        let affordable = |cost: &ManaCost| {
            let spell = Some((card_id.as_str(), face));
            let total = self.compute_face_cost(seat, &cost.add(&tax), spell, 0, None, None);
            self.can_afford_spell(seat, &total, group.id, card_id)
        };
        let can_afford = free
            || match &opt.mana_cost {
                Some(cost) => affordable(cost),
                None => face
                    .mana_cost
                    .iter()
                    .chain(face.alternative_costs.iter().filter_map(|c| match c {
                        Cost::Mana(cost) => Some(cost),
                        _ => None,
                    }))
                    .any(affordable),
            };
        if !can_afford {
            return false;
        }
        if !self.can_choose_modes_and_targets(seat, group.id, face) {
            return false;
        }
        for cost in &face.additional_costs {
            if let Cost::Sacrifice { filter, count } = cost
                && !self.can_pay_sacrifice(seat, group.id, filter, count)
            {
                return false;
            }
        }
        self.can_pay_spell_keyword_cost(seat, group.id, face, &ManaCost::default())
    }

    fn apply_single_cast_face(
        &mut self,
        seat: usize,
        group_id: GroupId,
        opt: &FaceOption,
    ) -> Result<CastFaceStep, DecisionError> {
        if opt.is_land {
            self.pending_cast = None;
            self.cast_checkpoint = None;
            self.pending_request = None;
            self.release_pins();
            self.execute_play_land(seat, group_id, opt.face_index)?;
            return Ok(CastFaceStep::PlayedLand);
        }
        if let Some(ref mut p) = self.pending_cast {
            p.face_index = Some(opt.face_index);
            p.is_fused = opt.is_fused;
            p.is_prototyped = opt.is_prototyped;
            p.face_down = opt.is_face_down;
            p.mutate = opt.is_mutate;
            p.keyword_cast = opt.keyword_cast.clone();
            if opt.is_alternative {
                p.alternative_cost = opt.mana_cost.clone();
            }
        }
        Ok(CastFaceStep::Ready)
    }

    pub(crate) fn cast_active_face<'a>(def: &'a CardDef, pending: &PendingCast) -> &'a CardFace {
        if pending.face_down {
            crate::facedown::face_down_face()
        } else if pending.is_fused && def.faces.len() >= 2 {
            &def.face
        } else {
            def.face_to_cast(
                pending.face_index.unwrap_or(0),
                pending.keyword_cast.as_ref(),
            )
        }
    }

    fn spell_mode_request(
        &self,
        seat: usize,
        group_id: GroupId,
        pending: &PendingCast,
        active_face: &CardFace,
        cancellable: bool,
    ) -> Option<DecisionRequest> {
        let modes = active_face.modal_modes()?;
        if pending.modes_chosen {
            return None;
        }
        let instead = self.chooses_other_modes(modes, pending);
        let (_, max_m) = modes.min_max_for(instead);
        (max_m > 0).then(|| {
            let request = self.mode_request(
                seat,
                group_id,
                modes,
                instead,
                cancellable,
                Some(Source::spell(group_id, active_face)),
            );
            let request = self.with_payable_modes(request, pending, modes);
            self.with_escalate(request, pending, active_face)
        })
    }

    fn spell_x_request(
        &self,
        seat: usize,
        group_id: GroupId,
        pending: &PendingCast,
        def: &CardDef,
        active_face: &CardFace,
        cancellable: bool,
    ) -> Option<DecisionRequest> {
        let paid_x = self.optional_mana(pending).x > 0
            || pending
                .keyword_cast
                .as_ref()
                .is_some_and(|cast| cast.mana().x > 0);
        if !(active_face.has_x() || paid_x) || pending.x_value.is_some() {
            return None;
        }
        let max = if paid_x {
            None
        } else if pending.free
            || pending
                .keyword_cast
                .as_ref()
                .is_some_and(|cast| cast.mana().x == 0)
            || pending.alternative_cost.as_ref().is_some_and(|c| c.x == 0)
                && active_face.mana_cost.as_ref().is_some_and(|mc| mc.x > 0)
        {
            Some(Qty::ZERO)
        } else {
            None
        };
        let asker = Self::cast_asker(def, active_face, pending);
        Some(DecisionRequest::ChooseX {
            seat,
            spell_group_id: group_id,
            min: Qty::ZERO,
            max,
            cancellable,
            source_name: asker.source_name,
            text: asker.text,
            pays_life: false,
            assists: None,
        })
    }

    fn spell_target_specs(
        &self,
        seat: usize,
        group_owner: usize,
        pending: &PendingCast,
        def: &CardDef,
        active_face: &CardFace,
    ) -> Vec<TargetSpec> {
        let raw_targets = if pending.mutate {
            vec![Self::mutate_target_spec(group_owner)]
        } else if pending.is_fused && def.faces.len() >= 2 {
            let mut t = def.faces[0].targets_for_modes(&pending.chosen_modes);
            t.extend(def.faces[1].targets_for_modes(&pending.chosen_modes));
            t
        } else {
            active_face.targets_for_modes(&pending.chosen_modes)
        };
        let source = Source::spell(pending.spell_group_id, active_face);
        self.target_slots_to_ask(seat, raw_targets, source)
    }

    #[allow(clippy::too_many_arguments)]
    fn spell_targets_request(
        &mut self,
        seat: usize,
        group_id: GroupId,
        def: &CardDef,
        active_face: &CardFace,
        targets: &[TargetSpec],
        cancellable: bool,
    ) -> Option<DecisionRequest> {
        let asker = {
            let pending = self.pending_cast.as_ref()?;
            if pending.targets_chosen
                || targets.is_empty()
                || pending.chosen_targets.len() >= targets.len()
            {
                return None;
            }
            Self::cast_asker(def, active_face, pending)
        };
        let mut legal_choices = Vec::new();
        for spec in targets {
            legal_choices.push(self.get_legal_target_choices(
                seat,
                &spec.filter,
                Some(Source::spell(group_id, active_face)),
            ));
        }
        if Self::nothing_to_target(targets, &legal_choices) {
            return None;
        }
        Some(self.targets_request(
            seat,
            group_id,
            targets.to_vec(),
            legal_choices,
            cancellable,
            crate::target_choice::Asker {
                source_name: asker.source_name,
                text: asker.text,
            },
        ))
    }

    fn spell_division_request(
        &self,
        seat: usize,
        pending: &PendingCast,
        def: &CardDef,
        active_face: &CardFace,
    ) -> Option<DecisionRequest> {
        if !pending.division.is_empty() {
            return None;
        }
        let asker = Self::cast_asker(def, active_face, pending);
        self.division_request(seat, active_face, asker.source_name, asker.text)
    }

    fn spell_sacrifice_request(
        &self,
        seat: usize,
        group_id: GroupId,
        pending: &PendingCast,
        def: &CardDef,
        active_face: &CardFace,
        cancellable: bool,
    ) -> Result<Option<DecisionRequest>, DecisionError> {
        if pending.sacrifice_done {
            return Ok(None);
        }
        for cost in &active_face.additional_costs {
            if let Cost::Sacrifice { filter, count } = cost {
                let options = self.sacrifice_options(seat, group_id, filter);
                if options.is_empty() {
                    return Err(DecisionError::InvalidDecision(
                        "No sacrifice targets available".to_string(),
                    ));
                }
                let count_qty = match count {
                    Value::Fixed(q) => q.clone(),
                    _ => Qty::ONE,
                };
                let asker = Self::cast_asker(def, active_face, pending);
                return Ok(Some(DecisionRequest::ChooseSacrifice {
                    seat,
                    filter: filter.clone(),
                    count: count_qty,
                    up_to: false,
                    materials_at_least: None,
                    options,
                    cancellable,
                    source_name: asker.source_name,
                    text: asker.text,
                }));
            }
        }
        Ok(None)
    }

    fn spell_exile_cost_request(
        &self,
        seat: usize,
        group_id: GroupId,
        pending: &PendingCast,
        def: &CardDef,
        active_face: &CardFace,
        cancellable: bool,
    ) -> Option<DecisionRequest> {
        if pending.exile_cost.is_some() {
            return None;
        }
        for cost in &active_face.additional_costs {
            if let Cost::MayExileFromGraveyard { filter, max } = cost {
                let options = self.exile_cost_options(seat, group_id, filter);
                if options.is_empty() {
                    break;
                }
                let asker = Self::cast_asker(def, active_face, pending);
                return Some(DecisionRequest::ChooseGraveyardCards {
                    seat,
                    object: group_id,
                    options,
                    max: *max,
                    min_mana_value: 0,
                    min_cards: 0,
                    cost: true,
                    purpose: crate::decision::GraveyardCardsPurpose::Exile,
                    cancellable,
                    source_name: asker.source_name,
                    text: String::new(),
                });
            }
        }
        None
    }

    fn spell_behold_request(
        &self,
        seat: usize,
        group_id: GroupId,
        pending: &PendingCast,
        def: &CardDef,
        active_face: &CardFace,
        cancellable: bool,
    ) -> Option<DecisionRequest> {
        if pending.behold.is_some() {
            return None;
        }
        let (filter, quality, or_pay) = Self::behold_cost(active_face)?;
        let options = self.behold_options(seat, group_id, filter);
        let asker = Self::cast_asker(def, active_face, pending);
        Some(DecisionRequest::ChooseBehold {
            seat,
            quality: quality.clone(),
            options,
            or_pay: or_pay.clone(),
            cancellable,
            source_name: asker.source_name,
            text: asker.text,
        })
    }

    fn set_pending_spell_cost(
        &mut self,
        seat: usize,
        group_id: GroupId,
        card_id: &str,
        def: &CardDef,
        active_face: &CardFace,
    ) {
        let Some(pending) = self.pending_cast.as_ref() else {
            return;
        };
        let declined_behold_cost = Self::behold_cost(active_face)
            .and_then(|(_, _, or_pay)| or_pay.clone())
            .filter(|_| pending.behold == Some(None))
            .unwrap_or_default();
        let base_cost = self
            .spell_base_cost(def, active_face, pending)
            .add(&self.commander_tax_cost(group_id))
            .add(&declined_behold_cost)
            .add(&pending.keyword_cost.paid.clone().unwrap_or_default());
        let x_u32 = pending
            .x_value
            .as_ref()
            .and_then(|q| q.to_i64())
            .unwrap_or(0)
            .max(0) as u32;
        let mut kicker_cost = Some(self.optional_mana(pending).apply_x(x_u32));
        if let Some(modes) = active_face.modal_modes()
            && let Some(extra) = Self::chosen_mode_costs(modes, &pending.chosen_modes)
        {
            kicker_cost = Some(match kicker_cost {
                Some(k) => k.add(&extra),
                None => extra,
            });
        }
        let total_cost = self.compute_spell_cost_for(
            seat,
            &base_cost,
            Some(card_id),
            x_u32,
            kicker_cost.as_ref(),
            Some(&pending.chosen_targets),
        );
        let total_cost = self.less_the_bargain(pending, active_face, total_cost);
        let total_cost = self.less_the_harmonized(pending, total_cost);
        let total_cost = self.less_the_sacrifice(pending, total_cost);
        let total_cost = crate::keywords::delve::less_the_delve(pending, total_cost);
        let total_cost = crate::keywords::assist::less_the_assist(pending, total_cost);
        if let Some(ref mut p) = self.pending_cast {
            p.cost = total_cost;
        }
    }

    pub(crate) fn finish_cast(
        &mut self,
        seat: usize,
        _spell_group_id: GroupId,
        targets: Vec<TargetChoice>,
    ) -> Result<DecisionOutcome, DecisionError> {
        if let Some(ref mut pending) = self.pending_cast {
            pending.chosen_targets = targets;
            pending.targets_chosen = true;
        }
        self.advance_cast(seat)
    }

    pub(crate) fn continue_payment(&mut self) -> Result<DecisionOutcome, DecisionError> {
        let pending = self
            .pending_cast
            .clone()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;
        let seat = pending.seat;
        let before_pool = self.players[seat].mana_pool.total();
        let cost = pending.cost.clone();
        let spell = self.pending_cast_spell_state(&pending);
        let pool_covers = self
            .spendable_pool(seat, spell.as_ref())
            .pay_with_life(&cost)
            == Some(0);
        if pool_covers
            && self
                .pay_pool_with_life_for(seat, &cost, spell.as_ref())
                .is_some()
        {
            if let Some(paid) = pending.action {
                return self.finish_paid_action(*paid);
            }
            if let Some(activation) = pending.activation {
                self.put_ability_on_stack(seat, activation, pending.chosen_targets)?;
            } else {
                let spent = self.pool_spent_since(seat, &before_pool);
                self.note_spell_mana_spent(seat, spent);
                self.put_spell_on_stack(seat, pending.spell_group_id, pending.chosen_targets)?;
            }
            self.pending_cast = None;
            self.pending_request = None;
            self.reveal_pending_drawn_cards(seat);
            if self.casts_during_resolution() {
                self.after_copy_cast(seat);
            } else if self.pending_resolution.is_some() {
                self.continue_resolution();
                self.release_pins();
            }
            return Ok(DecisionOutcome::Handled);
        }
        let can_auto = self.can_auto_pay(seat, &cost, spell.as_ref());
        Ok(DecisionOutcome::Ask(DecisionRequest::PayMana {
            seat,
            remaining: unpaid_part(&self.spendable_pool(seat, spell.as_ref()), &cost),
            mana_pool: Box::new(self.players[seat].mana_pool.clone()),
            can_auto_pay: can_auto,
            mana_abilities: self.mana_ability_actions(seat),
            convoke: self.convoke_options(seat, spell.as_ref(), &cost),
            payable_with_life: self.symbols_payable_with_life(&pending),
            cost,
            cancellable: self.cast_can_be_taken_back(),
        }))
    }

    pub(crate) fn can_afford(&self, seat: usize, cost: &ManaCost) -> bool {
        self.can_afford_for(seat, cost, None)
    }

    pub(crate) fn can_afford_spell(
        &self,
        seat: usize,
        cost: &ManaCost,
        card: GroupId,
        card_id: &str,
    ) -> bool {
        let state = Self::card_spell_state(seat, card_id);
        let spell = SpellToPay {
            card,
            state: &state,
        };
        self.can_afford_for(seat, cost, Some(spell))
    }

    pub(crate) fn can_afford_pending(&self, pending: &PendingCast, cost: &ManaCost) -> bool {
        let state = self.pending_cast_spell_state(pending);
        let spell = state.as_ref().map(|state| SpellToPay {
            card: pending.spell_group_id,
            state,
        });
        self.can_afford_for(pending.seat, cost, spell)
            && match pending.harmonized {
                Some(crate::keywords::harmonize::Harmonized::With(creature)) => {
                    self.can_afford_without(pending.seat, cost, creature, spell)
                }
                _ => true,
            }
    }

    fn can_afford_for(&self, seat: usize, cost: &ManaCost, spell: Option<SpellToPay>) -> bool {
        let state = spell.map(|spell| spell.state);
        let cost = &self.cost_after_delve(seat, cost, spell);
        self.can_auto_pay(seat, cost, state)
            || self.payable_by_hand(seat, cost, spell, None)
            || self
                .cost_after_convoke_without_mana_sources(seat, state, cost)
                .is_some_and(|(_, rest)| self.payable_by_hand(seat, &rest, spell, None))
            || self
                .costs_with_assist(seat, cost, spell)
                .iter()
                .any(|rest| {
                    self.can_auto_pay(seat, rest, state)
                        || self.payable_by_hand(seat, rest, spell, None)
                })
    }

    pub(crate) fn plan_affordable(
        &self,
        seat: usize,
        pool: &ManaPool,
        sources: &[ManaSource],
        cost: &ManaCost,
    ) -> bool {
        let cost = &self.payable_cost(seat, cost);
        plan_payment(pool, sources, cost).is_some_and(|plan| {
            plan.life == 0 || self.players[seat].life >= Qty::from(i64::from(plan.life))
        })
    }

    pub(crate) fn can_afford_without(
        &self,
        seat: usize,
        cost: &ManaCost,
        used: GroupId,
        spell: Option<SpellToPay>,
    ) -> bool {
        let state = spell.map(|spell| spell.state);
        let mut sources = self.mana_sources(seat, &[], state);
        if spell.is_some() && sources.iter().all(|source| source.group != used) {
            return true;
        }
        for source in &mut sources {
            if source.group == used {
                source.qty = &source.qty - &Qty::ONE;
            }
        }
        sources.retain(|s| s.qty.is_positive());
        let pool = self.spendable_pool(seat, state);
        self.plan_affordable(seat, &pool, &sources, cost)
            || self.payable_by_hand(seat, cost, spell, Some(used))
    }

    pub(crate) fn can_auto_pay(
        &self,
        seat: usize,
        cost: &ManaCost,
        spell: Option<&ObjectState>,
    ) -> bool {
        let sources = self.mana_sources(seat, &[], spell);
        let pool = self.spendable_pool(seat, spell);
        self.plan_affordable(seat, &pool, &sources, cost)
    }

    pub(crate) fn mana_sources(
        &self,
        seat: usize,
        targeted: &[TargetChoice],
        spell: Option<&ObjectState>,
    ) -> Vec<ManaSource> {
        let mut sources = Vec::new();
        for g in &self.battlefield.groups {
            if self.effective_controller(g) != seat || !self.can_pay_tap_cost(g) {
                continue;
            }
            if !self.has_card_def(&g.state.kind) {
                continue;
            }
            let mut abilities = Vec::new();
            for (index, ab) in self.abilities_in_play(g).iter().enumerate() {
                let Ability::Activated {
                    costs,
                    effects,
                    restrictions,
                    is_mana_ability: true,
                    keyword,
                } = ab
                else {
                    continue;
                };
                if costs.as_slice() != [Cost::Tap]
                    || effects.len() != 1
                    || restrictions.contains(&mtg_ir::ActivationRestriction::OnlyOnce)
                    || restrictions.contains(&mtg_ir::ActivationRestriction::OncePerTurn)
                    || self
                        .restriction_blocker(seat, g, index, restrictions, *keyword)
                        .is_some()
                {
                    continue;
                }
                let Some((_, mana, restriction)) = effects.iter().find_map(|e| e.added_mana())
                else {
                    continue;
                };
                let restriction = restriction
                    .map(|r| r.with_chosen(self.ability_chosen(g.id, &g.state).as_ref()));
                if let Some(r) = &restriction
                    && !self.restriction_allows(seat, r, spell)
                {
                    continue;
                }
                if let Some(mana) = self.source_mana(seat, g, mana) {
                    abilities.push((mana, restriction));
                }
            }
            if let Some(one_tap) = combine_mana_abilities(abilities) {
                sources.push(ManaSource {
                    group: g.id,
                    qty: g.qty.clone(),
                    mana: one_tap.mana,
                    limits: one_tap.limited_colors,
                    keep_untapped: targeted.contains(&TargetChoice::Object(g.id)),
                    snow: self.is_snow_permanent(g),
                    convoke: None,
                });
            }
        }
        self.add_convoke_sources(seat, spell, &mut sources);
        sources
    }

    fn source_mana(
        &self,
        seat: usize,
        g: &crate::object::Group,
        mana: &ManaProduction,
    ) -> Option<SourceMana> {
        let amount_of = |amount| {
            let context = self.ability_context(g.id, &g.state);
            let amount = self.eval_context_value(amount, &context);
            amount.to_usize().and_then(|n| u32::try_from(n).ok())
        };
        let (amount, options, mode) = match mana {
            ManaProduction::Fixed(cost) => return Some(SourceMana::Fixed(cost.clone())),
            ManaProduction::ChosenColor { amount } => {
                let Some(mtg_ir::ChosenValue::Color { color }) =
                    self.ability_chosen(g.id, &g.state)
                else {
                    return None;
                };
                (
                    amount_of(amount)?,
                    color.to_mana_color().into_iter().collect(),
                    ChoiceMode::Same,
                )
            }
            ManaProduction::CouldProduce { filter, any_type } => (
                1,
                self.mana_types_could_produce(seat, g.id, filter, *any_type),
                ChoiceMode::Same,
            ),
            ManaProduction::Circled => (1, self.circled_colors(g.id), ChoiceMode::Same),
            ManaProduction::Flexible {
                amount,
                options,
                mode,
            } => (amount_of(amount)?, options.iter().copied().collect(), *mode),
            ManaProduction::CommanderColorIdentity { amount, mode } => {
                (amount_of(amount)?, self.commander_mana_options(seat), *mode)
            }
        };
        if options.is_empty() || (mode == ChoiceMode::Same && amount > 1 && options.len() > 1) {
            return None;
        }
        Some(SourceMana::Choice { amount, options })
    }

    pub(crate) fn float_mana_of_sacrificed(
        &mut self,
        seat: usize,
        cost: &ManaCost,
        sacrifices: &[(GroupId, Qty)],
    ) {
        if sacrifices.is_empty() {
            return;
        }
        let all = self.mana_sources(seat, &[], None);
        let mut rest = all.clone();
        for source in &mut rest {
            if let Some((_, q)) = sacrifices.iter().find(|(g, _)| *g == source.group) {
                source.qty = &source.qty - q;
            }
        }
        rest.retain(|s| s.qty.is_positive());
        let pool = &self.players[seat].mana_pool;
        if plan_payment(pool, &rest, cost).is_some() {
            return;
        }
        let Some(plan) = plan_payment(pool, &all, cost) else {
            return;
        };
        let mut left: Vec<(GroupId, i64)> = sacrifices
            .iter()
            .map(|(g, q)| (*g, q.to_i64().unwrap_or(0)))
            .collect();
        for tap in plan.taps {
            if let Some((_, n)) = left.iter_mut().find(|(g, n)| *g == tap.group && *n > 0) {
                *n -= 1;
                for (color, restriction) in tap.mana {
                    self.players[seat].mana_pool.add_limited(
                        color,
                        &Qty::ONE,
                        restriction.as_ref(),
                    );
                }
            }
        }
    }

    pub(crate) fn auto_pay_mana(
        &mut self,
        seat: usize,
        cost: &ManaCost,
        targeted: &[TargetChoice],
    ) -> Result<(), DecisionError> {
        self.auto_pay_mana_for(seat, cost, targeted, None)
            .map(|_| ())
    }

    pub(crate) fn pool_spent_since(&self, seat: usize, before: &Qty) -> u64 {
        (before - &self.players[seat].mana_pool.total())
            .to_i64()
            .unwrap_or(0)
            .max(0) as u64
    }

    pub(crate) fn auto_pay_mana_for(
        &mut self,
        seat: usize,
        cost: &ManaCost,
        targeted: &[TargetChoice],
        spell: Option<&ObjectState>,
    ) -> Result<u64, DecisionError> {
        let sources = self.mana_sources(seat, targeted, spell);
        let mut cost = self.payable_cost(seat, cost);
        let plan = plan_payment(&self.spendable_pool(seat, spell), &sources, &cost)
            .ok_or_else(|| DecisionError::InvalidDecision("Could not pay mana cost".to_string()))?;
        for (creature, pip) in &plan.convokes {
            self.tap_for_convoke(*creature);
            cost = without_pip(&cost, *pip);
        }
        for tap in plan.taps {
            let snow = self.group_is_snow(tap.group);
            let new_split_id = self.gen_group_id();
            let (mut split, place) = self
                .battlefield
                .split_off_in_place(tap.group, &Qty::ONE, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(tap.group.0))?;
            split.state.tapped = true;
            if self.activity.is_some() {
                let ab_idx = self.abilities_in_play(&split).iter().position(|ab| {
                    matches!(
                        ab,
                        Ability::Activated {
                            is_mana_ability: true,
                            costs,
                            effects,
                            ..
                        } if costs.as_slice() == [Cost::Tap] && effects.len() == 1
                    )
                });
                if let Some(ab_idx) = ab_idx {
                    self.record_mana_activation(&split.state, ab_idx, true);
                }
            }
            let tapped_id = self.put_back_paying_source(tap.group, split, place, &Qty::ONE);
            self.emit_becomes_tapped(tapped_id, Qty::ONE);
            let mana: Vec<_> = tap
                .mana
                .into_iter()
                .map(|(color, restriction)| crate::replacement::ProducedMana {
                    color,
                    qty: Qty::ONE,
                    restriction,
                })
                .collect();
            let snow_mana = if snow {
                Qty::from(mana.len() as u64)
            } else {
                Qty::ZERO
            };
            let tap = crate::mana_payment::ManaSourceTap {
                source: tapped_id,
                tapped: Qty::ONE,
                snow,
            };
            self.produce_mana(seat, &tap, mana, snow_mana);
        }
        self.resolve_mana_triggers();
        let before = self.players[seat].mana_pool.total();
        let Some(life) = self.pay_pool_with_life_for(seat, &cost, spell) else {
            return Err(DecisionError::InvalidDecision(
                "Could not pay mana cost".to_string(),
            ));
        };
        let spent = self.pool_spent_since(seat, &before);
        if spell.is_some() {
            self.note_symbols_paid_with_life(life);
        }
        self.pay_life(seat, &Qty::from(i64::from(life)));
        Ok(spent)
    }

    pub(crate) fn logged_spell_name(&self, card_id: &str, spell: &ObjectState) -> Option<String> {
        if spell.face_down {
            return Some(FACE_DOWN_NAME.to_string());
        }
        let def = self.catalog.peek(card_id)?;
        let turned = spell.current_face > 0 && def.layout != crate::catalog::CardLayout::Split;
        (spell.cast_as_adventure || turned)
            .then(|| def.faces.get(1).map(|face| face.name.clone()))
            .flatten()
    }

    pub(crate) fn put_spell_on_stack(
        &mut self,
        seat: usize,
        spell_group_id: GroupId,
        targets: Vec<TargetChoice>,
    ) -> Result<(), DecisionError> {
        self.cast_checkpoint = None;
        let new_split_id = self.gen_group_id();
        let from_graveyard = self
            .pending_cast
            .as_ref()
            .map(|p| p.from_graveyard)
            .unwrap_or(false);
        let is_exile = self.exile.find(spell_group_id).is_some();
        let is_command = self.command.find(spell_group_id).is_some();
        let (split_group, from_zone) = if from_graveyard {
            let sg = self.players[seat]
                .graveyard
                .split_off(spell_group_id, &Qty::ONE, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(spell_group_id.0))?;
            (sg, ZoneId::Graveyard(seat))
        } else if is_exile {
            let sg = self
                .exile
                .split_off(spell_group_id, &Qty::ONE, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(spell_group_id.0))?;
            (sg, ZoneId::Exile)
        } else if is_command {
            let sg = self
                .command
                .split_off(spell_group_id, &Qty::ONE, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(spell_group_id.0))?;
            (sg, ZoneId::Command)
        } else if self.players[seat].hand.find(spell_group_id).is_none() {
            let sg = self.players[seat]
                .library
                .split_off(spell_group_id, &Qty::ONE, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(spell_group_id.0))?;
            (sg, ZoneId::Library(seat))
        } else {
            let sg = self.players[seat]
                .hand
                .split_off(spell_group_id, &Qty::ONE, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(spell_group_id.0))?;
            (sg, ZoneId::Hand(seat))
        };

        let card_id = match &split_group.state.kind {
            ObjectKind::Card(id) => id.clone(),
            _ => {
                return Err(DecisionError::InvalidDecision(
                    "Token cannot be cast".to_string(),
                ));
            }
        };

        self.lki
            .record(spell_group_id, split_group.state.clone(), from_zone);

        if split_group.state.prepare_copy {
            self.unprepare_for_cast(seat, &card_id);
        }
        let mut stack_state = split_group.state;
        let cast_from_face_down_exile = from_zone == ZoneId::Exile && stack_state.face_down;
        if from_zone == ZoneId::Command
            && let Some(commander) = stack_state.commander
        {
            self.record_commander_cast(seat, commander, &card_id);
        }
        self.note_crime_if_committed(seat, &targets);
        stack_state.targets = targets;
        stack_state.face_down = false;
        stack_state.controller = PlayerId(seat);
        stack_state.exiled_with = None;
        if from_zone == ZoneId::Exile {
            stack_state.counters.clear();
            stack_state.applied_effects.clear();
        }
        stack_state.may_cast_by = None;
        stack_state.may_cast_alt_cost = None;
        stack_state.may_play = None;
        if let Some(ref pending) = self.pending_cast {
            stack_state.chosen_modes = pending.chosen_modes.clone();
            stack_state.x_value = pending.x_value.clone();
            stack_state.division = pending.division.clone();
            stack_state.colors_spent = pending.colors_spent.clone();
            stack_state.convoke_mark = pending.convoke_mark;
            stack_state.phyrexian_paid_with_life = pending.phyrexian_paid_with_life;
            stack_state.mana_spent = pending.mana_spent;
            stack_state.spells_cast_before = self.spells_cast_this_turn();
            stack_state.cast_for = pending.keyword_cast.as_ref().map(|cast| cast.keyword);
            stack_state.optional_costs_paid = pending.optional.clone().unwrap_or_default();
            if let Some(seat) = pending.gift_to {
                stack_state.chosen = Some(mtg_ir::ChosenValue::Player { seat });
            }
            if let Some(placed) = pending
                .kicker_sticker
                .as_ref()
                .and_then(|kicker| kicker.placed.clone())
            {
                stack_state.stickers.push(placed);
            }
            stack_state.spliced = pending.spliced.clone().unwrap_or_default();
            stack_state.additional_cost_paid = if matches!(pending.behold, Some(Some(_))) {
                Some(KeywordAction::Behold)
            } else {
                pending.keyword_cost.paid_action
            };
            self.set_cast_form(&mut stack_state, pending, &card_id);
            stack_state.plotted = None;
            stack_state.warped = None;
            stack_state.discarded = None;
            stack_state.sneaks_at = pending
                .keyword_cost
                .joins_attack
                .filter(|_| crate::keywords::sneak::sneaks(&stack_state));
            stack_state.on_an_adventure = false;
            stack_state.face_down_viewers.clear();
            stack_state.mutating = pending.mutate;
            if pending.face_down {
                stack_state.face_down_ward = self.catalog.peek(&card_id).is_some_and(|d| {
                    d.faces.first().is_some_and(|f| {
                        f.alternative_costs
                            .iter()
                            .any(|c| matches!(c, mtg_ir::cost::Cost::Disguise(_)))
                    })
                });
            }
        }

        stack_state.cast_from_hand = matches!(from_zone, ZoneId::Hand(_))
            && self
                .catalog
                .peek(&card_id)
                .is_some_and(|def| !def.active_face(&stack_state).is_permanent());

        if stack_state.cast_for == Some(mtg_ir::KeywordId::Warp) {
            self.tally_mut(seat).nonland_left_or_warped = true;
        }
        if cast_from_face_down_exile && stack_state.cast_for != Some(mtg_ir::KeywordId::Foretell) {
            self.create_delayed_triggers_for_face_down_cast(seat);
        }
        let exile_cost = self
            .pending_cast
            .as_ref()
            .and_then(|p| p.exile_cost.clone())
            .unwrap_or_default();
        let delved = self
            .pending_cast
            .as_ref()
            .and_then(|p| p.delved.clone())
            .unwrap_or_default();
        let new_gid = self.gen_group_id();
        let new_gid = self
            .stack
            .push_top(Group::new(new_gid, Qty::ONE, stack_state));
        self.pay_exile_cost(seat, new_gid, &exile_cost);
        self.pay_exile_cost(seat, new_gid, &delved);
        self.pay_kicker_sticker(seat);
        self.sacrifice_offering();
        self.sacrifice_to_emerge();
        self.apply_spell_cast_static_grants(new_gid);
        self.give_suspend_haste(new_gid, seat);
        self.give_gained_abilities(new_gid, &card_id, seat);
        if matches!(from_zone, ZoneId::Graveyard(_)) {
            self.grant_abilities_to_graveyard_cast(new_gid, &card_id, seat);
        }
        self.emit_becomes_target(new_gid, &[]);
        self.trigger_ward(new_gid);
        self.stack_just_resolved = false;

        self.give_priority_after_action(seat);
        let face_name = self
            .stack
            .find(new_gid)
            .and_then(|spell| self.logged_spell_name(&card_id, &spell.state));
        self.log_events.push(LogEvent::CastSpell {
            seat,
            card_id: card_id.clone(),
            face_name,
        });
        self.players[seat].spells_cast_this_turn += 1;
        self.use_up_next_spell_effects(&card_id, seat);
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::SpellCast {
                spell: new_gid,
                card_id: Some(card_id),
                caster: seat,
                from_zone: Some(from_zone),
            },
            qty: Qty::ONE,
        });
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::ZoneChange {
                object: new_gid,
                from: from_zone,
                to: ZoneId::Stack,
            },
            qty: Qty::ONE,
        });
        Ok(())
    }

    fn grant_abilities_to_graveyard_cast(&mut self, spell: GroupId, card_id: &str, seat: usize) {
        let Some(def) = self.catalog.peek(card_id) else {
            return;
        };
        let Some(found) = self.graveyard_cast_gains(seat, card_id, &def.face) else {
            return;
        };
        for (source, gains) in found {
            for ability in gains {
                self.lock_in_spell_grant(
                    spell,
                    source,
                    seat,
                    ContinuousModification::AddAbility(Box::new(ability)),
                );
            }
        }
    }

    pub(crate) fn finish_activation(
        &mut self,
        seat: usize,
        group_id: GroupId,
        ability_index: usize,
        qty: Qty,
        targets: Vec<TargetChoice>,
    ) -> Result<DecisionOutcome, DecisionError> {
        if let Some(ref mut pending) = self.pending_cast {
            pending.chosen_targets = targets.clone();
            pending.targets_chosen = true;
        }
        let group = self
            .battlefield
            .find(group_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        if group.qty < qty {
            return Err(DecisionError::InsufficientQuantity);
        }
        if !self.has_card_def(&group.state.kind) {
            return Err(DecisionError::ObjectNotFound(group_id.0));
        }
        let (ability, granter_id, copy_link) = self
            .ability_with_link(group, ability_index)
            .ok_or_else(|| DecisionError::InvalidDecision("Ability not found".to_string()))?;
        let Ability::Activated {
            costs,
            effects,
            is_mana_ability,
            restrictions,
            keyword,
        } = ability.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not an activated ability".to_string(),
            ));
        };

        let costs = self.activation_costs(group, &costs, is_mana_ability, keyword);
        let mut mana_cost = self.pay_blight_before_the_source_acts(seat, &costs)?;

        let new_split_id = self.gen_group_id();
        let (mut split_group, place) = self
            .battlefield
            .split_off_in_place(group_id, &qty, new_split_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        let mut source_snapshot = ObjectSnapshot {
            old_group_id: group_id,
            state: split_group.state.clone(),
            zone: ZoneId::Battlefield,
            types: None,
        };

        let mut sacrificed = false;
        let mut sacrifices_granter = false;
        let mut sacrifices: Vec<(GroupId, Qty)> = Vec::new();
        let mut returned: Vec<GroupId> = Vec::new();
        let mut materials = None;
        let mut tapped: Vec<GroupId> = Vec::new();
        let mut crew_mark: Option<GroupId> = None;
        let mut counters_removed = Vec::new();
        let mut status_paid = PaidStatus::Unchanged;
        let mut station = false;
        let mut saddles = false;
        let mut stationed_by = None;

        *split_group
            .state
            .activations_this_turn
            .entry(ability_index)
            .or_insert(0) += 1;
        self.note_only_once(&ability, ability_index, &mut split_group.state, seat);

        for cost in &costs {
            match cost {
                Cost::Tap => {
                    split_group.state.tapped = true;
                    status_paid = PaidStatus::Tapped;
                }
                Cost::Loyalty(delta) => {
                    split_group.state.loyalty_activated_this_turn = true;
                    let current = split_group
                        .state
                        .counters
                        .get(&CounterKind::Loyalty)
                        .cloned()
                        .unwrap_or(Qty::ZERO);
                    if *delta > 0 {
                        let put = self.counters_put_to_pay(seat, CounterKind::Loyalty, *delta);
                        split_group
                            .state
                            .counters
                            .insert(CounterKind::Loyalty, &current + &put);
                    } else if *delta < 0 {
                        let minus = Qty::Small(-*delta);
                        if current < minus {
                            return Err(DecisionError::InvalidDecision(
                                "Not enough loyalty counters".to_string(),
                            ));
                        }
                        let remaining = &current - &minus;
                        if remaining.is_positive() {
                            split_group
                                .state
                                .counters
                                .insert(CounterKind::Loyalty, remaining);
                        } else {
                            split_group.state.counters.remove(&CounterKind::Loyalty);
                        }
                    }
                }
                Cost::SacrificeSelf => {
                    sacrificed = true;
                }
                Cost::SacrificeGranter => {
                    if qty != Qty::ONE || !self.can_sacrifice_granter(seat, granter_id) {
                        return Err(DecisionError::InvalidDecision(
                            "Cannot sacrifice the object that granted the ability".to_string(),
                        ));
                    }
                    sacrifices_granter = true;
                }
                Cost::Sacrifice { filter, count } => {
                    let chosen = self.take_sacrifice_choice(seat, group_id, filter, count)?;
                    sacrifices.extend(chosen);
                }
                Cost::PayLife(val) => {
                    if let Value::Fixed(q) = val {
                        self.pay_life(seat, q);
                    }
                }
                Cost::Mana(mc) => {
                    let x_u32 = self
                        .pending_cast
                        .as_ref()
                        .and_then(|p| p.x_value.as_ref())
                        .and_then(|q| q.to_i64())
                        .unwrap_or(0)
                        .max(0) as u32;
                    mana_cost = mana_cost.add(&mc.apply_x(x_u32));
                }
                Cost::Crew(_) => {
                    let mark = self.gen_group_id();
                    split_group.state.crewed_as.insert(mark);
                    crew_mark = Some(mark);
                }
                Cost::Saddle(_) => {
                    let mark = self.gen_group_id();
                    split_group.state.saddled_as.insert(mark);
                    crew_mark = Some(mark);
                    saddles = true;
                }
                Cost::Waterbend(_)
                | Cost::CollectEvidence(_)
                | Cost::Forage
                | Cost::ExileOthersFromGraveyard(_)
                | Cost::HandCard { .. }
                | Cost::Champion { .. }
                | Cost::Teamwork(_)
                | Cost::PromiseGift(_)
                | Cost::Optional { .. } => {
                    mana_cost = mana_cost.add(&self.pay_activation_keyword_cost(seat, cost)?);
                }
                Cost::Craft { .. } => {
                    materials = Some(std::mem::take(&mut self.activation_keyword_cost));
                }
                Cost::TapUntapped { .. } => {
                    tapped = std::mem::take(&mut self.activation_keyword_cost).returns;
                }
                Cost::ReturnToHand { .. } => {
                    returned = std::mem::take(&mut self.activation_keyword_cost).returns;
                }
                Cost::Station => {
                    station = true;
                }
                Cost::Untap => {
                    split_group.state.tapped = false;
                    status_paid = PaidStatus::Untapped;
                }
                Cost::ExertSelf => {
                    self.exert(
                        &mut split_group.state,
                        split_group.id,
                        seat,
                        false,
                        Qty::ONE,
                    );
                }
                Cost::PayPlayerCounters { kind, count } => {
                    self.pay_player_counters_cost(seat, *kind, count)?;
                }
                Cost::RemoveCounters { counter, count } => {
                    counters_removed.push(split_group.state.take_counters(*counter, count)?);
                }
                Cost::Morph(_)
                | Cost::Mutate(_)
                | Cost::Megamorph(_)
                | Cost::Disguise(_)
                | Cost::GenericMana(_)
                | Cost::PerCounter { .. }
                | Cost::ManaCostOf(_)
                | Cost::Blight(_)
                | Cost::MayExileFromGraveyard { .. }
                | Cost::Behold { .. }
                | Cost::ExileSelfFromGraveyard
                | Cost::DiscardSelf
                | Cost::RevealSelfFromHand => {}
                Cost::DiscardCard(count) => {
                    self.pay_discard_cost(seat, count)?;
                }
                Cost::Mill(n) => self.pay_mill_cost(seat, *n)?,
            }
        }

        let actual = self.return_paying_source(group_id, split_group, place, &qty, status_paid);
        self.emit_counters_removed(actual, &qty, counters_removed);
        self.tap_for_cost(tapped, group_id, actual);
        let crew = if station || crew_mark.is_some() {
            self.activation_crew.take().unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut crew_value = None;
        if let Some(mark) = crew_mark {
            crew_value = Some(self.tap_crew(actual, mark, crew, saddles));
        } else if let Some((creature, _)) = crew.first() {
            stationed_by = Some(self.tap_for_station(*creature));
        }
        self.float_mana_of_sacrificed(seat, &mana_cost, &sacrifices);
        self.float_mana_of_sacrificed(seat, &mana_cost, &one_of_each(&returned));
        let granter =
            granter_id.map(|id| self.granter_of_source(if id == group_id { actual } else { id }));
        let mut granter = match granter {
            Some(g) if g.group == actual => {
                Some(g).filter(|_| crate::granter::needs_granter(&effects))
            }
            other => self.pin_granter_if_needed(other, &(&costs, &effects)),
        };
        let source_group_id = actual;
        source_snapshot.old_group_id = actual;
        if let Some(materials) = materials {
            let permanents = materials.sacrifices.as_deref().unwrap_or_default();
            self.float_mana_of_sacrificed(seat, &mana_cost, permanents);
            self.exile_for_craft(seat, actual, &materials);
        }
        for permanent in returned {
            let permanent = if permanent == group_id {
                actual
            } else {
                permanent
            };
            self.return_permanent_for_cost(permanent);
        }
        self.name_moved_source(&mut sacrifices, group_id, actual);
        self.sacrifice_for_costs(
            &mut granter,
            CostSacrifices {
                others: sacrifices,
                granter: sacrifices_granter,
                source: sacrificed.then_some((actual, &qty)),
            },
        );

        let pending_activation = PendingActivation {
            source_group_id,
            ability_index,
            qty: qty.clone(),
            ability: Ability::Activated {
                costs,
                effects,
                is_mana_ability,
                restrictions,
                keyword,
            },
            source_snapshot,
            chosen_modes: self
                .pending_cast
                .as_ref()
                .map(|p| p.chosen_modes.clone())
                .unwrap_or_default(),
            x_value: crew_value
                .or_else(|| self.pending_cast.as_ref().and_then(|p| p.x_value.clone())),
            granter,
            copy_link,
            joins_attack: None,
            stationed_by,
        };

        if let Some(ref mut pending) = self.pending_cast {
            pending.cost = mana_cost;
            pending.activation = Some(pending_activation);
        } else {
            self.pending_cast = Some(PendingCast {
                chosen_targets: targets,
                targets_chosen: true,
                cost: mana_cost,
                activation: Some(pending_activation),
                ..PendingCast::new(seat, group_id)
            });
        }

        self.continue_payment()
    }

    fn put_back_paying_source(
        &mut self,
        pile: GroupId,
        source: crate::object::Group,
        place: crate::zone::TableSlot,
        qty: &Qty,
    ) -> GroupId {
        let others = self
            .battlefield
            .find(pile)
            .map_or(Qty::ZERO, |group| group.qty.clone());
        let returned = self.battlefield.put_back(place, source);
        if returned != pile {
            self.move_waiting_abilities(pile, returned, qty, &(&others + qty));
        }
        returned
    }

    pub(crate) fn return_paying_source(
        &mut self,
        pile: GroupId,
        source: crate::object::Group,
        place: crate::zone::TableSlot,
        qty: &Qty,
        status_paid: PaidStatus,
    ) -> GroupId {
        let returned = self.put_back_paying_source(pile, source, place, qty);
        // The cost changed the source in place: its tapped status, counters or activations.
        self.bump_characteristics_generation();
        match status_paid {
            PaidStatus::Unchanged => {}
            PaidStatus::Tapped => self.emit_becomes_tapped(returned, qty.clone()),
            PaidStatus::Untapped => self.emit_becomes_untapped(returned, qty.clone()),
        }
        returned
    }

    /// A source that paid part of the cost can have joined another pile, such as the tapped ones.
    pub(crate) fn name_moved_source(
        &self,
        sacrifices: &mut [(GroupId, Qty)],
        source: GroupId,
        source_now: GroupId,
    ) {
        if self.battlefield.find(source).is_none() {
            for (named, _) in sacrifices {
                if *named == source {
                    *named = source_now;
                }
            }
        }
    }

    pub(crate) fn sacrifice_for_costs(
        &mut self,
        granter: &mut Option<crate::granter::Granter>,
        sacrifices: CostSacrifices,
    ) {
        let named = *granter;
        if let Some(moved) = self.where_act_moved_granter(named, |game| {
            for (gid, q) in sacrifices.others {
                game.sacrifice_permanent(gid, &q);
            }
            if sacrifices.granter
                && let Some(g) = named
            {
                game.sacrifice_permanent(g.group, &Qty::ONE);
            }
            if let Some((source, qty)) = sacrifices.source {
                game.sacrifice_permanent(source, qty);
            }
        }) {
            *granter = Some(moved);
        }
    }

    pub(crate) fn sacrifice_options(
        &self,
        seat: usize,
        source: GroupId,
        filter: &Filter,
    ) -> Vec<(GroupId, Qty)> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| self.effective_controller(g) == seat)
            .filter_map(|g| {
                let qty = self.matching_in_group(g, filter, source, seat);
                qty.is_positive().then_some((g.id, qty))
            })
            .collect()
    }

    pub(crate) fn can_pay_sacrifice(
        &self,
        seat: usize,
        source: GroupId,
        filter: &Filter,
        count: &Value,
    ) -> bool {
        let needed = match count {
            Value::Fixed(q) => q.clone(),
            _ => Qty::ONE,
        };
        let available = self
            .sacrifice_options(seat, source, filter)
            .iter()
            .fold(Qty::ZERO, |acc, (_, q)| acc + q);
        available >= needed
    }

    pub(crate) fn begin_activation_sacrifice(
        &mut self,
        seat: usize,
        source: GroupId,
        costs: &[Cost],
        activation: crate::decision::Decision,
        asker: crate::ability_text::Asker,
    ) -> Result<CostChoice, DecisionError> {
        if self.activation_sacrifice.is_some() {
            return Ok(CostChoice::Settled);
        }
        let Some((filter, count)) = costs.iter().find_map(|c| match c {
            Cost::Sacrifice { filter, count } => Some((filter, count)),
            _ => None,
        }) else {
            return Ok(CostChoice::Settled);
        };
        let options = self.sacrifice_options(seat, source, filter);
        let count_qty = match count {
            Value::Fixed(q) => q.clone(),
            _ => Qty::ONE,
        };
        let available = options.iter().fold(Qty::ZERO, |acc, (_, q)| acc + q);
        if available < count_qty {
            return Err(DecisionError::InvalidDecision(
                "No sacrifice target".to_string(),
            ));
        }
        if available == count_qty {
            self.activation_sacrifice = Some(options);
            return Ok(CostChoice::Settled);
        }
        let prior = self
            .pending_request
            .clone()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        self.pending_activation = Some((activation, prior));
        Ok(CostChoice::Asked(DecisionRequest::ChooseSacrifice {
            seat,
            filter: filter.clone(),
            count: count_qty,
            up_to: false,
            materials_at_least: None,
            options,
            cancellable: true,
            source_name: asker.source_name,
            text: asker.text,
        }))
    }

    pub(crate) fn take_sacrifice_choice(
        &mut self,
        seat: usize,
        source: GroupId,
        filter: &Filter,
        count: &Value,
    ) -> Result<Vec<(GroupId, Qty)>, DecisionError> {
        if let Some(chosen) = self.activation_sacrifice.take() {
            return Ok(chosen);
        }
        let mut needed = match count {
            Value::Fixed(q) => q.clone(),
            _ => Qty::ONE,
        };
        let mut chosen = Vec::new();
        for (gid, q) in self.sacrifice_options(seat, source, filter) {
            if !needed.is_positive() {
                break;
            }
            let take = q.min(needed.clone());
            needed -= &take;
            chosen.push((gid, take));
        }
        if needed.is_positive() {
            return Err(DecisionError::InvalidDecision(
                "No sacrifice target".to_string(),
            ));
        }
        Ok(chosen)
    }

    pub(crate) fn begin_activation_crew(
        &mut self,
        seat: usize,
        vehicle: GroupId,
        costs: &[Cost],
        activation: crate::decision::Decision,
    ) -> Result<CostChoice, DecisionError> {
        if self.activation_crew.is_some() {
            return Ok(CostChoice::Settled);
        }
        let Some((keyword, power)) = costs.iter().find_map(|c| match c {
            Cost::Crew(p) => Some((KeywordId::Crew, *p)),
            Cost::Saddle(p) => Some((KeywordId::Saddle, *p)),
            Cost::Station => Some((KeywordId::Station, 0)),
            _ => None,
        }) else {
            return Ok(CostChoice::Settled);
        };
        let options = self.crew_options(seat, vehicle, keyword);
        if options.is_empty() || crate::keywords::crew::total_power(&options) < i64::from(power) {
            return Err(DecisionError::InvalidDecision(
                "Not enough power to tap for this".to_string(),
            ));
        }
        let prior = self
            .pending_request
            .clone()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        self.pending_activation = Some((activation, prior));
        Ok(CostChoice::Asked(DecisionRequest::ChooseCrew {
            seat,
            vehicle,
            keyword,
            power,
            options,
            cancellable: true,
        }))
    }

    pub(crate) fn discard_cost_count(count: &Value) -> usize {
        match count {
            Value::Fixed(q) => q.to_i64().unwrap_or(1).max(0) as usize,
            _ => 1,
        }
    }

    pub(crate) fn is_being_cast(&self, card: GroupId) -> bool {
        self.pending_cast
            .as_ref()
            .is_some_and(|cast| cast.spell_group_id == card)
    }

    /// The cards that can pay a cost: a card that is being cast is on the stack already
    /// (rule 601.2a).
    pub(crate) fn hand_cards(&self, seat: usize) -> Vec<GroupId> {
        let mut cards = Vec::new();
        for g in &self.players[seat].hand.groups {
            let copies = g.qty.to_i64().unwrap_or(1).max(0) as usize;
            cards.extend(std::iter::repeat_n(g.id, copies));
        }
        if let Some(own) = cards.iter().position(|id| self.is_being_cast(*id)) {
            cards.remove(own);
        }
        cards
    }

    pub(crate) fn can_pay_discard(&self, seat: usize, count: &Value) -> bool {
        self.hand_cards(seat).len() >= Self::discard_cost_count(count)
    }

    pub(crate) fn begin_activation_discard(
        &mut self,
        seat: usize,
        costs: &[Cost],
        activation: crate::decision::Decision,
    ) -> Result<CostChoice, DecisionError> {
        if self.activation_discard.is_some() {
            return Ok(CostChoice::Settled);
        }
        let Some(count) = costs.iter().find_map(|c| match c {
            Cost::DiscardCard(n) => Some(Self::discard_cost_count(n)),
            _ => None,
        }) else {
            return Ok(CostChoice::Settled);
        };
        if count == 0 {
            return Ok(CostChoice::Settled);
        }
        let cards = self.hand_cards(seat);
        if cards.len() < count {
            return Err(DecisionError::InvalidDecision(
                "Not enough cards to discard".to_string(),
            ));
        }
        if cards.len() == count {
            self.activation_discard = Some(cards);
            return Ok(CostChoice::Settled);
        }
        let prior = self
            .pending_request
            .clone()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        self.pending_activation = Some((activation, prior));
        let mut distinct = cards;
        distinct.dedup();
        Ok(CostChoice::Asked(DecisionRequest::DiscardToHandSize {
            seat,
            count,
            cards: distinct,
        }))
    }

    pub(crate) fn pay_discard_cost(
        &mut self,
        seat: usize,
        count: &Value,
    ) -> Result<(), DecisionError> {
        let chosen = match self.activation_discard.take() {
            Some(chosen) => chosen,
            None => {
                let wanted = Self::discard_cost_count(count);
                let mut picked = self.hand_cards(seat);
                picked.truncate(wanted);
                if picked.len() < wanted {
                    return Err(DecisionError::InvalidDecision(
                        "Not enough cards to discard".to_string(),
                    ));
                }
                picked
            }
        };
        self.discard_hand_cards(seat, &chosen);
        Ok(())
    }

    pub(crate) fn sacrifice_permanent(&mut self, gid: GroupId, qty: &Qty) {
        let Some(group) = self.battlefield.find(gid) else {
            return;
        };
        let state = group.state.clone();
        let owner = state.owner.0;
        self.record_battlefield_lki(gid, state);
        let earlier = self.game_events.len();
        self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
            under: None,
            object: gid,
            from: ZoneId::Battlefield,
            to: ZoneId::Graveyard(owner),
            qty: qty.clone(),
        });
        let left_as = self.game_events[earlier..]
            .iter()
            .find_map(|event| match event.kind {
                crate::events::GameEventKind::ZoneChange {
                    object,
                    from: ZoneId::Battlefield,
                    ..
                } => Some(object),
                _ => None,
            });
        self.game_events.insert(
            earlier,
            crate::events::GameEvent {
                kind: crate::events::GameEventKind::Sacrificed {
                    object: left_as.unwrap_or(gid),
                },
                qty: qty.clone(),
            },
        );
    }

    pub(crate) fn put_ability_on_stack(
        &mut self,
        seat: usize,
        activation: PendingActivation,
        targets: Vec<TargetChoice>,
    ) -> Result<(), DecisionError> {
        self.cast_checkpoint = None;
        let source_card_id = match &activation.source_snapshot.state.kind {
            ObjectKind::Card(id) => Some(id.clone()),
            _ => None,
        };
        let effects = match &activation.ability {
            Ability::Activated { effects, .. } => effects.clone(),
            _ => Vec::new(),
        };

        let keyword = match &activation.ability {
            Ability::Activated { keyword, .. } => *keyword,
            _ => None,
        };
        let ab_on_stack = AbilityOnStack {
            source_group_id: activation.source_group_id,
            source_card_id,
            source_snapshot: Some(Box::new(activation.source_snapshot)),
            ability_index: Some(activation.ability_index),
            ability: Some(activation.ability),
            kind: AbilityKind::Activated,
            controller: PlayerId(seat),
            targets: targets.clone(),
            chosen_modes: activation.chosen_modes.clone(),
            x_value: activation.x_value.clone(),
            effects,
            trigger_context: None,
            granter: activation.granter,
            copy_link: activation.copy_link,
            joins_attack: activation.joins_attack,
            stationed_by: activation.stationed_by,
        };

        let taps_a_crew = matches!(
            ab_on_stack.ability,
            Some(Ability::Activated {
                keyword: Some(KeywordId::Crew | KeywordId::Saddle | KeywordId::Station),
                ..
            })
        );
        let mut stack_state = ObjectState::new_ability(ab_on_stack, PlayerId(seat));
        self.note_crime_if_committed(seat, &targets);
        stack_state.targets = targets;
        stack_state.chosen_modes = activation.chosen_modes;
        if !taps_a_crew {
            stack_state.x_value = activation.x_value;
        }

        let ability_name = self.public_object_name(&stack_state);
        self.log_events.push(crate::game::LogEvent::Note(format!(
            "Seat {} activates {ability_name}",
            seat + 1
        )));
        let new_gid = self.gen_group_id();
        let new_gid = self
            .stack
            .push_top(Group::new(new_gid, activation.qty.clone(), stack_state));
        self.hold_acted_on(new_gid);
        self.emit_becomes_target(new_gid, &[]);
        self.trigger_ward(new_gid);
        self.stack_just_resolved = false;
        self.give_priority_after_action(seat);
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::AbilityActivated {
                source: activation.source_group_id,
                is_mana: false,
                player: seat,
                keyword,
            },
            qty: activation.qty,
        });
        Ok(())
    }
}

impl Game {
    pub(crate) fn reveal_pending_drawn_cards(&mut self, seat: usize) {
        let mut revealed_any = false;
        for g in &mut self.players[seat].hand.groups {
            if g.state.face_down {
                g.state.face_down = false;
                revealed_any = true;
            }
        }
        if revealed_any || !self.pending_reveals.is_empty() {
            self.offer_pending_reveal();
        }
    }

    pub(crate) fn apply_cancel_cast(&mut self) -> Result<DecisionOutcome, DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        if !req.cancellable() {
            return Err(DecisionError::InvalidDecision(
                "Cannot cancel a mandatory choice".to_string(),
            ));
        }
        if self.decline_permanent_pick() {
            return Ok(DecisionOutcome::Handled);
        }
        if let Some((_, prior_request)) = self.pending_activation.take() {
            self.clear_activation_answers();
            return Ok(DecisionOutcome::Ask(prior_request));
        }
        if self.pending_cast.is_none() {
            return Err(DecisionError::InvalidDecision(
                "No spell is being cast".to_string(),
            ));
        }
        self.restore_cast_checkpoint()?;
        self.decision_log.push(Decision::CancelCast);
        Ok(DecisionOutcome::Handled)
    }

    /// A player who can't finish a cast takes it back (rule 733.1). A cast that an effect offers
    /// goes back to the offer. An effect that says to cast the spell leaves no way back.
    fn cast_can_be_taken_back(&self) -> bool {
        self.pending_resolution.is_none()
            || self.cast_checkpoint.is_some() && self.library_moved_at.is_none()
    }

    pub(crate) fn keep_cast_checkpoint(&mut self) {
        let mut checkpoint = self.clone();
        checkpoint.cast_checkpoint = None;
        checkpoint.decision_log = Vec::new();
        checkpoint.library_moved_at = None;
        self.library_moved_at = None;
        self.cast_logged_from = self.decision_log.len();
        self.cast_checkpoint = Some(Box::new(checkpoint));
    }

    /// The mana abilities that stay activated when the cast is taken back: a player can't undo
    /// what moved a card out of a library.
    fn mana_that_stays(&self) -> Vec<Decision> {
        let Some(until) = self.library_moved_at else {
            return Vec::new();
        };
        let mut kept = Vec::new();
        let mut keeps = false;
        let cast = self.decision_log.iter().enumerate();
        for (index, decision) in cast.skip(self.cast_logged_from + 1) {
            match decision {
                Decision::ActivateAbility { .. } => keeps = index < until,
                Decision::ConvokeWith { .. } | Decision::PaySymbolWithLife { .. } => keeps = false,
                _ => {}
            }
            if keeps {
                kept.push(decision.clone());
            }
        }
        kept
    }

    pub(crate) fn restore_cast_checkpoint(&mut self) -> Result<(), DecisionError> {
        let kept = self.mana_that_stays();
        let checkpoint = self.cast_checkpoint.take().ok_or_else(|| {
            DecisionError::InvalidDecision("This cast cannot be undone".to_string())
        })?;
        let log = std::mem::take(&mut self.decision_log);
        let activity = self.activity.take();
        *self = *checkpoint;
        self.activity = activity;
        self.pending_activation = None;
        self.clear_activation_answers();
        for decision in kept {
            self.advance();
            self.submit(decision)?;
        }
        self.decision_log = log;
        Ok(())
    }

    pub(crate) fn apply_cast_spell(
        &mut self,
        group_id: crate::object::GroupId,
    ) -> Result<DecisionOutcome, DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let DecisionRequest::Priority { seat, actions, .. } = req else {
            return Err(DecisionError::InvalidDecision(
                "CastSpell only valid with priority".to_string(),
            ));
        };
        if !actions.contains(&PriorityAction::CastSpell { group_id }) {
            return Err(DecisionError::InvalidDecision(
                "Cannot cast spell right now".to_string(),
            ));
        }

        let seat = *seat;
        let from_graveyard = self.players[seat].graveyard.find(group_id).is_some();
        let card_id = if from_graveyard {
            self.players[seat]
                .graveyard
                .find(group_id)
                .and_then(|g| match &g.state.kind {
                    ObjectKind::Card(id) => Some(id.clone()),
                    _ => None,
                })
        } else {
            self.players[seat]
                .hand
                .find(group_id)
                .or_else(|| {
                    self.exile.find(group_id).filter(|g| {
                        g.state.may_cast_by == Some(seat)
                            || (g.state.owner == PlayerId(seat)
                                && (g.state.on_an_adventure
                                    || g.state.prepare_copy
                                    || g.state.plotted.is_some()
                                    || g.state.warped.is_some()
                                    || g.state.face_down_viewers.contains(&PlayerId(seat))))
                    })
                })
                .or_else(|| {
                    self.command
                        .find(group_id)
                        .filter(|g| g.state.commander.is_some() && g.state.owner == PlayerId(seat))
                })
                .or_else(|| {
                    self.players[seat]
                        .library
                        .top()
                        .filter(|g| g.id == group_id)
                })
                .and_then(|g| match &g.state.kind {
                    ObjectKind::Card(id) => Some(id.clone()),
                    _ => None,
                })
        }
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

        let _def = self
            .catalog
            .peek(&card_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

        self.keep_cast_checkpoint();

        self.pending_cast = Some(PendingCast {
            from_graveyard,
            alternative_cost: self
                .exile
                .find(group_id)
                .and_then(|g| g.state.may_cast_alt_cost.clone()),
            ..PendingCast::new(seat, group_id)
        });
        let outcome = self.advance_cast(seat)?;
        self.decision_log.push(Decision::CastSpell { group_id });
        Ok(outcome)
    }

    pub(crate) fn apply_choose_targets(
        &mut self,
        targets: Vec<crate::object::TargetChoice>,
    ) -> Result<DecisionOutcome, DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let DecisionRequest::ChooseTargets {
            seat,
            spell_group_id,
            targets: specs,
            legal_choices,
            current,
            ..
        } = req
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing targets".to_string(),
            ));
        };
        let mut seat = *seat;
        let spell_group_id = *spell_group_id;

        let retargets = self.pending_retarget.is_some();
        let required = (0..specs.len())
            .rposition(|slot| {
                if retargets {
                    current.get(slot).is_some_and(TargetChoice::is_chosen)
                } else {
                    !specs[slot].up_to
                }
            })
            .map_or(0, |last| last + 1);
        if targets.len() > specs.len() || targets.len() < required {
            return Err(DecisionError::InvalidDecision(
                "Wrong target count".to_string(),
            ));
        }
        for (idx, target) in targets.iter().enumerate() {
            let left_out = !target.is_chosen() && specs[idx].up_to && !retargets;
            if !left_out && !legal_choices[idx].contains(target) {
                return Err(DecisionError::InvalidDecision(
                    "Illegal target choice".to_string(),
                ));
            }
        }
        for index in 0..targets.len() {
            if !self.differs_from_earlier(specs, &targets, index) {
                return Err(DecisionError::InvalidDecision(
                    "The same target cannot be chosen twice for one target".to_string(),
                ));
            }
        }

        if self.pending_retarget.is_some() && self.pending_retarget_one {
            let current = match &self.pending_request {
                Some(DecisionRequest::ChooseTargets { current, .. }) => current.clone(),
                _ => Vec::new(),
            };
            let changed = targets.iter().zip(&current).filter(|(a, b)| a != b).count();
            let changeable = match &self.pending_request {
                Some(DecisionRequest::ChooseTargets { legal_choices, .. }) => legal_choices
                    .iter()
                    .zip(&current)
                    .any(|(c, orig)| c.iter().any(|x| x != orig)),
                _ => false,
            };
            if changed > 1 || (changeable && changed == 0) {
                return Err(DecisionError::InvalidDecision(
                    "Exactly one target must change".to_string(),
                ));
            }
        }
        let filled = Self::fill_target_slots(specs, &targets);
        self.decision_log.push(Decision::ChooseTargets { targets });
        let targets = filled;
        let targets = match self.advance_target_stage(&targets) {
            crate::target_choice::StageOutcome::NotStaged => targets,
            crate::target_choice::StageOutcome::Asked => return Ok(DecisionOutcome::Handled),
            crate::target_choice::StageOutcome::Done(controller, all) => {
                seat = controller;
                all
            }
        };
        let targets = if targets.iter().any(TargetChoice::is_chosen) {
            self.hold_targets(targets)
        } else {
            Vec::new()
        };
        if let Some(copy) = self.pending_retarget.take() {
            self.pending_retarget_one = false;
            let before = self
                .stack
                .find_mut(copy)
                .map(|run| std::mem::replace(&mut run.state.targets, targets));
            if let Some(before) = before {
                self.emit_becomes_target(copy, &before);
            }
            self.pending_request = None;
            self.offer_next_new_targets();
            if self.pending_retarget.is_some() {
                return Ok(DecisionOutcome::Handled);
            }
            self.priority_player = Some(self.active_player);
            self.consecutive_passes = 0;
            if self.pending_resolution.is_some() {
                self.continue_resolution();
                self.release_pins();
            }
            return Ok(DecisionOutcome::Handled);
        }
        if let Some(pt) = self.pending_trigger.take() {
            self.put_triggered_ability_on_stack_with_targets(pt, targets);
            self.pending_request = self.process_pending_triggers_apnap();
            return Ok(DecisionOutcome::Handled);
        }
        if self
            .pending_cast
            .as_ref()
            .is_some_and(|pending| pending.activation.is_some())
        {
            return self.finish_pending_activation(seat, targets);
        }
        self.finish_cast(seat, spell_group_id, targets)
    }

    pub(crate) fn apply_choose_modes(
        &mut self,
        modes: Vec<usize>,
    ) -> Result<DecisionOutcome, DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let seat = req
            .seat()
            .ok_or_else(|| DecisionError::InvalidDecision("Request has no seat".to_string()))?;
        let DecisionRequest::ChooseModes { escalate, .. } = req else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseModes".to_string(),
            ));
        };
        let escalate = escalate.clone();
        if let DecisionRequest::ChooseModes {
            min_modes,
            max_modes,
            legal_modes,
            modes: mode_names,
            allow_repeat,
            pawprint_budget,
            mode_pawprints,
            ..
        } = req
            && let Some(why) = crate::modal::mode_choice_error(
                mode_names.len(),
                *min_modes,
                *max_modes,
                legal_modes,
                *allow_repeat,
                *pawprint_budget,
                mode_pawprints,
                &modes,
            )
        {
            return Err(DecisionError::InvalidDecision(why));
        }
        if self.pending_modal_trigger.is_some() && self.pending_cast.is_none() {
            self.finish_modal_trigger(modes)?;
            return Ok(DecisionOutcome::Handled);
        }
        if !modes.is_empty() {
            self.note_dilemma(seat);
        }
        let escalated = crate::keywords::escalate::costs_beyond_the_first(&escalate, modes.len());
        if let Some(ref mut pending) = self.pending_cast {
            pending.chosen_modes = modes.clone();
            pending.modes_chosen = true;
            pending.escalated = escalated;
        }
        self.decision_log.push(Decision::ChooseModes { modes });
        self.advance_cast(seat)
    }

    pub(crate) fn apply_choose_x(
        &mut self,
        x_value: crate::qty::Qty,
    ) -> Result<DecisionOutcome, DecisionError> {
        if self.pending_enter_copy.is_some() {
            self.apply_enter_pay_amount(x_value)?;
            return Ok(DecisionOutcome::ClearAnsweredIfUnchanged);
        }
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let seat = req
            .seat()
            .ok_or_else(|| DecisionError::InvalidDecision("Request has no seat".to_string()))?;
        let DecisionRequest::ChooseX {
            min, max, assists, ..
        } = req
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseX".to_string(),
            ));
        };
        let assists = assists.is_some();
        if &x_value < min || max.as_ref().is_some_and(|m| &x_value > m) {
            return Err(DecisionError::InvalidDecision(
                "X value out of bounds".to_string(),
            ));
        }
        if assists {
            let outcome = self.pay_assist(&x_value)?;
            self.decision_log.push(Decision::ChooseX { x_value });
            return Ok(outcome);
        }
        if let Some(x) = x_value.to_i64()
            && self.cast_prohibited_with_x(u32::try_from(x).unwrap_or(u32::MAX))
        {
            return Err(DecisionError::InvalidDecision(
                "An effect prevents casting this spell with that X".to_string(),
            ));
        }
        if let Some(ref mut pending) = self.pending_cast {
            pending.x_value = Some(x_value.clone());
        }
        self.decision_log.push(Decision::ChooseX { x_value });
        self.advance_cast(seat)
    }

    pub(crate) fn apply_choose_sacrifice(
        &mut self,
        choices: Vec<(crate::object::GroupId, crate::qty::Qty)>,
    ) -> Result<DecisionOutcome, DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let seat = req
            .seat()
            .ok_or_else(|| DecisionError::InvalidDecision("Request has no seat".to_string()))?;
        let DecisionRequest::ChooseSacrifice {
            count,
            options,
            up_to,
            ..
        } = req
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseSacrifice".to_string(),
            ));
        };
        if *up_to {
            let chosen = choices.iter().fold(Qty::ZERO, |sum, (_, qty)| &sum + qty);
            check_sacrifice(&choices, options, &chosen)?;
            return self.finish_devour(choices);
        }
        check_sacrifice(&choices, options, count)?;

        if self.pending_activation.is_some() {
            self.activation_sacrifice = Some(choices.clone());
            return self.resume_activation(Decision::ChooseSacrifice { choices });
        }

        let waits_for_others = self.pending_cast.is_none()
            && self
                .pending_resolution
                .as_mut()
                .is_some_and(|res| res.context.sacrifice_later(&choices));
        for (gid, qty) in choices.iter().filter(|_| !waits_for_others) {
            let sacrificed = self.as_acted_on(*gid, qty);
            if self.pending_cast.is_none()
                && let Some(res) = &mut self.pending_resolution
            {
                res.context.acted_on_late.extend(sacrificed);
            }
            self.sacrifice_permanent(*gid, qty);
        }

        if self.pending_cast.is_none()
            && let Some(res) = &mut self.pending_resolution
        {
            res.context.record_late_objects();
            self.decision_log
                .push(Decision::ChooseSacrifice { choices });
            self.pending_request = None;
            self.continue_resolution();
            self.release_pins();
            return Ok(DecisionOutcome::Handled);
        }

        if let Some(ref mut pending) = self.pending_cast {
            pending.sacrifice_done = true;
        }
        self.decision_log
            .push(Decision::ChooseSacrifice { choices });
        self.advance_cast(seat)
    }

    pub(crate) fn apply_choose_face(
        &mut self,
        choice_index: usize,
    ) -> Result<DecisionOutcome, DecisionError> {
        if self.pending_read_ahead.is_some() {
            self.apply_read_ahead_choice(choice_index)?;
            return Ok(DecisionOutcome::ClearAnsweredIfUnchanged);
        }
        if self.pending_mutate.is_some() {
            self.apply_mutate_choice(choice_index)?;
            return Ok(DecisionOutcome::ClearAnsweredIfUnchanged);
        }
        if self
            .pending_sticker_keepers
            .first()
            .is_some_and(|k| k.asking)
        {
            self.apply_sticker_keeper_choice(choice_index)?;
            return Ok(DecisionOutcome::ClearAnsweredIfUnchanged);
        }
        if self.pending_arrangements.first().is_some_and(|a| a.asking) {
            self.apply_arrangement_choice(choice_index)?;
            return Ok(DecisionOutcome::ClearAnsweredIfUnchanged);
        }
        let (seat, opt) = {
            let req = self
                .pending_request
                .as_ref()
                .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
            let seat = req
                .seat()
                .ok_or_else(|| DecisionError::InvalidDecision("Request has no seat".to_string()))?;
            let DecisionRequest::ChooseFace { options, .. } = req else {
                return Err(DecisionError::InvalidDecision(
                    "Not expecting ChooseFace".to_string(),
                ));
            };
            let opt = options.get(choice_index).cloned().ok_or_else(|| {
                DecisionError::InvalidDecision("Face choice index out of bounds".to_string())
            })?;
            (seat, opt)
        };
        if opt.is_land {
            let group_id = self
                .pending_cast
                .as_ref()
                .map(|p| p.spell_group_id)
                .ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending cast for land play".to_string())
                })?;
            self.pending_cast = None;
            self.cast_checkpoint = None;
            self.pending_request = None;
            self.release_pins();
            self.execute_play_land(seat, group_id, opt.face_index)?;
            self.decision_log
                .push(Decision::ChooseFace { choice_index });
            return Ok(DecisionOutcome::Handled);
        }
        if let Some(ref mut pending) = self.pending_cast {
            pending.face_index = Some(opt.face_index);
            pending.is_fused = opt.is_fused;
            pending.is_prototyped = opt.is_prototyped;
            pending.face_down = opt.is_face_down;
            pending.mutate = opt.is_mutate;
            pending.keyword_cast = opt.keyword_cast.clone();
            if opt.is_alternative {
                pending.alternative_cost = opt.mana_cost.clone();
            }
        }
        self.decision_log
            .push(Decision::ChooseFace { choice_index });
        self.advance_cast(seat)
    }
}
