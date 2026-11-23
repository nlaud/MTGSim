use crate::decision::{DecisionError, DecisionRequest};
use crate::game::{Game, LogEvent, PendingActivation, PendingCast};
use crate::mana_payment::{ManaSource, SourceMana, plan_payment, unpaid_part};
use crate::object::{
    AbilityKind, AbilityOnStack, Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice,
};
use crate::qty::Qty;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::cost::Cost;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::{ChoiceMode, ManaProduction};
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};

/// Which mana abilities may pay a cost.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourceUse {
    /// Abilities whose only cost is tapping the source, which auto pay may activate.
    TapOnly,
    /// Also abilities that sacrifice the source, which the player may activate by hand.
    AnyManaAbility,
}

impl Game {
    /// The modes of a modal spell or ability whose targets all have a legal choice.
    pub(crate) fn legal_mode_indices(
        &self,
        seat: usize,
        modes: &mtg_ir::mode::Modes,
    ) -> Vec<usize> {
        modes
            .modes
            .iter()
            .enumerate()
            .filter(|(_, mode)| {
                let mut specs: Vec<&TargetSpec> = mode.targets.iter().collect();
                specs.extend(mode.effects.iter().filter_map(|e| e.target_spec()));
                specs.iter().all(|spec| match &spec.filter {
                    TargetFilter::PerOpponent(_) => true,
                    filter => !self.get_legal_target_choices(seat, filter).is_empty(),
                })
            })
            .map(|(i, _)| i)
            .collect()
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

    /// The total cost of casting a spell (rule 601.2f). `targets` are the chosen targets, or
    /// `None` while the spell is only being checked for castability.
    pub fn compute_spell_cost_for(
        &self,
        seat: usize,
        base_cost: &ManaCost,
        card_id: Option<&str>,
        x_val: u32,
        kicker_cost: Option<&ManaCost>,
        targets: Option<&[TargetChoice]>,
    ) -> ManaCost {
        let mut total = base_cost.apply_x(x_val);
        if let Some(kc) = kicker_cost {
            total = total.add(kc);
        }

        let mut increases = ManaCost::default();
        let mut reductions = ManaCost::default();

        // 1. Continuous effects
        for rec in &self.continuous_effects {
            if let Some(ref cond) = rec.condition
                && !self.cost_condition_holds(cond, rec.controller, targets)
            {
                continue;
            }
            match &rec.modification {
                ContinuousModification::CostIncrease(mc) => {
                    if rec.controller == seat || rec.filter.is_none() {
                        increases = increases.add(mc);
                    }
                }
                ContinuousModification::CostReduction(mc) => {
                    if rec.controller == seat || rec.filter.is_none() {
                        reductions = reductions.add(mc);
                    }
                }
                _ => {}
            }
        }

        // The card being cast: its own cost changes, and which spells the filters of other
        // permanents' cost changes apply to.
        let cast_def = card_id.and_then(|id| self.catalog.get(id));
        let cast_face = cast_def.as_ref().map(|def| &def.face);

        // 2. The spell's own cost changes, such as "this spell costs {2} less to cast if ..."
        if let Some(face) = cast_face {
            for ab in &face.abilities {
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
                for m in &sa.modifications {
                    match m {
                        ContinuousModification::CostIncrease(mc) => {
                            increases = increases.add(mc);
                        }
                        ContinuousModification::CostReduction(mc) => {
                            reductions = reductions.add(mc);
                        }
                        _ => {}
                    }
                }
            }
        }

        // 3. Static abilities on battlefield
        for g in &self.battlefield.groups {
            let ctrl = g.state.controller.0;
            if let Some(def) = self.get_card_def(&g.state.kind) {
                for ab in &def.active_face(&g.state).abilities {
                    if let Ability::Static(sa) = ab {
                        if let Some(ref cond) = sa.condition
                            && !self.cost_condition_holds(cond, ctrl, targets)
                        {
                            continue;
                        }
                        // "Soldier spells you cast cost {1} less": the filter is about the
                        // spell being cast, when it is known.
                        let applies = match (cast_face, &sa.filter) {
                            (Some(face), filter) if !matches!(filter, Filter::SelfRef) => filter
                                .matches_static(
                                    &face.card_types,
                                    &face.supertypes,
                                    &face.subtypes,
                                    &face.colors(),
                                    false,
                                    ctrl == seat,
                                ),
                            _ => true,
                        };
                        if !applies {
                            continue;
                        }
                        for m in &sa.modifications {
                            match m {
                                ContinuousModification::CostIncrease(mc) => {
                                    increases = increases.add(mc);
                                }
                                ContinuousModification::CostReduction(mc) => {
                                    if ctrl == seat {
                                        reductions = reductions.add(mc);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }

        total = total.add(&increases);
        total = total.reduce(&reductions);
        total
    }

    /// Whether the condition of a cost change holds for the spell being cast. A condition on the
    /// spell's targets looks at the chosen ones; before targets are chosen it holds when any
    /// permanent could be such a target, so the spell shows as castable (rule 601.2f).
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
                    TargetChoice::Player(_) => false,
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

    pub(crate) fn advance_cast(&mut self, seat: usize) -> Result<(), DecisionError> {
        let pending = self
            .pending_cast
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;

        if let Some(ref activation) = pending.activation {
            // It's an activated ability
            if let Some(modes) = activation.ability.modal_modes() {
                if pending.chosen_modes.is_empty() {
                    let (min_m, max_m) = modes.min_max();
                    if min_m > 0 {
                        self.pending_request = Some(DecisionRequest::ChooseModes {
                            seat,
                            spell_group_id: pending.spell_group_id,
                            min_modes: min_m,
                            max_modes: max_m,
                            modes: modes.modes.iter().map(|m| m.description.clone()).collect(),
                            legal_modes: self.legal_mode_indices(seat, modes),
                        });
                        return Ok(());
                    }
                }
            }

            if activation.ability.has_x() && pending.x_value.is_none() {
                self.pending_request = Some(DecisionRequest::ChooseX {
                    seat,
                    spell_group_id: pending.spell_group_id,
                    min: Qty::ZERO,
                    max: None,
                });
                return Ok(());
            }

            let targets =
                TargetSpec::into_slots(activation.ability.targets_for_modes(&pending.chosen_modes));
            if !targets.is_empty() && pending.chosen_targets.len() < targets.len() {
                let mut legal_choices = Vec::new();
                for spec in &targets {
                    legal_choices.push(self.get_legal_target_choices(seat, &spec.filter));
                }
                self.pending_request = Some(DecisionRequest::ChooseTargets {
                    seat,
                    spell_group_id: pending.spell_group_id,
                    targets,
                    legal_choices,
                });
                return Ok(());
            }

            let costs = match &activation.ability {
                Ability::Activated { costs, .. } => costs.clone(),
                _ => Vec::new(),
            };
            if !pending.sacrifice_done {
                for cost in &costs {
                    if let Cost::Sacrifice { filter, count } = cost {
                        let options: Vec<(GroupId, Qty)> = self
                            .battlefield
                            .groups
                            .iter()
                            .filter(|g| {
                                g.state.controller.0 == seat
                                    && self.matches_filter_static(g, filter, seat)
                            })
                            .map(|g| (g.id, g.qty.clone()))
                            .collect();
                        if options.is_empty() {
                            return Err(DecisionError::InvalidDecision(
                                "No sacrifice targets available".to_string(),
                            ));
                        }
                        let count_qty = match count {
                            Value::Fixed(q) => q.clone(),
                            _ => Qty::ONE,
                        };
                        self.pending_request = Some(DecisionRequest::ChooseSacrifice {
                            seat,
                            filter: filter.clone(),
                            count: count_qty,
                            options,
                        });
                        return Ok(());
                    }
                }
            }

            let mut mana_cost = ManaCost::default();
            for cost in &costs {
                if let Cost::Mana(mc) = cost {
                    let x_u32 = pending
                        .x_value
                        .as_ref()
                        .and_then(|q| q.to_i64())
                        .unwrap_or(0)
                        .max(0) as u32;
                    mana_cost = mana_cost.add(&mc.apply_x(x_u32));
                }
            }
            if let Some(ref mut p) = self.pending_cast {
                p.cost = mana_cost;
                if let Some(ref mut act) = p.activation {
                    act.chosen_modes = p.chosen_modes.clone();
                    act.x_value = p.x_value.clone();
                }
            }
            return self.continue_payment();
        }

        // Spell cast
        let group_id = pending.spell_group_id;
        let is_flashback = pending.is_flashback;
        let kicker_paid = pending.kicker_paid;
        let group = if is_flashback {
            self.players[seat].graveyard.find(group_id)
        } else if let Some(g) = self.exile.find(group_id) {
            Some(g)
        } else {
            self.players[seat].hand.find(group_id)
        }
        .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

        let card_id = match &group.state.kind {
            ObjectKind::Card(id) => id.clone(),
            _ => {
                return Err(DecisionError::InvalidDecision(
                    "Token cannot be cast".to_string(),
                ));
            }
        };
        let def = self
            .catalog
            .get(&card_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

        // 0. Check face choice
        if pending.face_index.is_none() {
            let options = crate::multiface::available_face_options(
                &def,
                seat,
                is_flashback,
                group.state.on_an_adventure,
            );
            if options.len() > 1 {
                self.pending_request = Some(DecisionRequest::ChooseFace {
                    seat,
                    spell_group_id: group_id,
                    options,
                });
                return Ok(());
            } else if let Some(opt) = options.first() {
                if let Some(ref mut p) = self.pending_cast {
                    p.face_index = Some(opt.face_index);
                    p.is_fused = opt.is_fused;
                    p.is_prototyped = opt.is_prototyped;
                    p.kicker_paid = opt.is_kicked;
                    if opt.is_alternative {
                        p.alternative_cost = opt.mana_cost.clone();
                    }
                }
            }
        }

        let pending = self
            .pending_cast
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;
        let chosen_face_idx = pending.face_index.unwrap_or(0);
        let is_fused = pending.is_fused;
        let is_prototyped = pending.is_prototyped;

        let active_face = if is_fused && def.faces.len() >= 2 {
            &def.face
        } else {
            def.faces.get(chosen_face_idx).unwrap_or(&def.face)
        };

        // 1. Check modes
        if let Some(modes) = active_face.modal_modes() {
            if pending.chosen_modes.is_empty() {
                let (min_m, max_m) = modes.min_max();
                if min_m > 0 {
                    self.pending_request = Some(DecisionRequest::ChooseModes {
                        seat,
                        spell_group_id: group_id,
                        min_modes: min_m,
                        max_modes: max_m,
                        modes: modes.modes.iter().map(|m| m.description.clone()).collect(),
                        legal_modes: self.legal_mode_indices(seat, modes),
                    });
                    return Ok(());
                }
            }
        }

        // 2. Check X value
        if active_face.has_x() && pending.x_value.is_none() {
            self.pending_request = Some(DecisionRequest::ChooseX {
                seat,
                spell_group_id: group_id,
                min: Qty::ZERO,
                max: None,
            });
            return Ok(());
        }

        // 3. Check targets
        let raw_targets = if is_fused && def.faces.len() >= 2 {
            let mut t = def.faces[0].targets_for_modes(&pending.chosen_modes);
            t.extend(def.faces[1].targets_for_modes(&pending.chosen_modes));
            t
        } else {
            active_face.targets_for_modes(&pending.chosen_modes)
        };
        let mut targets = Vec::new();
        for spec in TargetSpec::into_slots(raw_targets) {
            if let TargetFilter::PerOpponent(ref inner) = spec.filter {
                for (other_seat, _) in self.players.iter().enumerate() {
                    if other_seat != seat {
                        targets.push(TargetSpec::single(match &**inner {
                            TargetFilter::Permanent(f) => {
                                TargetFilter::Permanent(Filter::And(vec![
                                    f.clone(),
                                    Filter::ControlledByPlayer(other_seat),
                                ]))
                            }
                            other => other.clone(),
                        }));
                    }
                }
            } else {
                targets.push(spec);
            }
        }

        if !targets.is_empty() && pending.chosen_targets.len() < targets.len() {
            let mut legal_choices = Vec::new();
            for spec in &targets {
                legal_choices.push(self.get_legal_target_choices(seat, &spec.filter));
            }
            self.pending_request = Some(DecisionRequest::ChooseTargets {
                seat,
                spell_group_id: group_id,
                targets,
                legal_choices,
            });
            return Ok(());
        }

        // 4. Check sacrifice cost
        if !pending.sacrifice_done {
            for cost in &active_face.additional_costs {
                if let Cost::Sacrifice { filter, count } = cost {
                    let options: Vec<(GroupId, Qty)> = self
                        .battlefield
                        .groups
                        .iter()
                        .filter(|g| {
                            g.state.controller.0 == seat
                                && self.matches_filter_static(g, filter, seat)
                        })
                        .map(|g| (g.id, g.qty.clone()))
                        .collect();
                    if options.is_empty() {
                        return Err(DecisionError::InvalidDecision(
                            "No sacrifice targets available".to_string(),
                        ));
                    }
                    let count_qty = match count {
                        Value::Fixed(q) => q.clone(),
                        _ => Qty::ONE,
                    };
                    self.pending_request = Some(DecisionRequest::ChooseSacrifice {
                        seat,
                        filter: filter.clone(),
                        count: count_qty,
                        options,
                    });
                    return Ok(());
                }
            }
        }

        // 5. Total cost determination (Rule 601.2f)
        let base_cost = if let Some(ref alt) = pending.alternative_cost {
            alt.clone()
        } else if is_fused && def.faces.len() >= 2 {
            match (&def.faces[0].mana_cost, &def.faces[1].mana_cost) {
                (Some(l), Some(r)) => l.add(r),
                (Some(l), None) => l.clone(),
                (None, Some(r)) => r.clone(),
                (None, None) => ManaCost::default(),
            }
        } else if is_flashback {
            active_face
                .alternative_costs
                .iter()
                .find_map(|c| match c {
                    Cost::Flashback(mc) => Some(mc.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| active_face.mana_cost.clone().unwrap_or_default())
        } else if is_prototyped && def.faces.len() >= 2 {
            def.faces[1].mana_cost.clone().unwrap_or_default()
        } else {
            active_face.mana_cost.clone().unwrap_or_default()
        };

        let kicker_cost = if kicker_paid {
            active_face.additional_costs.iter().find_map(|c| match c {
                Cost::Kicker(mc) => Some(mc),
                _ => None,
            })
        } else {
            None
        };

        let x_u32 = pending
            .x_value
            .as_ref()
            .and_then(|q| q.to_i64())
            .unwrap_or(0)
            .max(0) as u32;

        let total_cost = self.compute_spell_cost_for(
            seat,
            &base_cost,
            Some(&card_id),
            x_u32,
            kicker_cost,
            Some(&pending.chosen_targets),
        );
        if let Some(ref mut p) = self.pending_cast {
            p.cost = total_cost;
        }

        self.continue_payment()
    }

    pub(crate) fn finish_cast(
        &mut self,
        seat: usize,
        _spell_group_id: GroupId,
        targets: Vec<TargetChoice>,
    ) -> Result<(), DecisionError> {
        if let Some(ref mut pending) = self.pending_cast {
            pending.chosen_targets = targets;
        }
        self.advance_cast(seat)
    }

    /// Pays the pending cast from the mana pool once the pool covers the cost, and puts the
    /// spell on the stack. Until then it asks for payment, showing the part still unpaid, so
    /// mana the player adds by hand counts toward the cost.
    pub(crate) fn continue_payment(&mut self) -> Result<(), DecisionError> {
        let pending = self
            .pending_cast
            .clone()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;
        let seat = pending.seat;
        let cost = pending.cost;
        if self.players[seat].mana_pool.pay(&cost) {
            if let Some(activation) = pending.activation {
                self.put_ability_on_stack(seat, activation, pending.chosen_targets)?;
            } else {
                self.put_spell_on_stack(seat, pending.spell_group_id, pending.chosen_targets)?;
            }
            self.pending_cast = None;
            self.pending_request = None;
            return Ok(());
        }
        let can_auto = self.can_auto_pay(seat, &cost);
        self.pending_request = Some(DecisionRequest::PayMana {
            seat,
            remaining: unpaid_part(&self.players[seat].mana_pool, &cost),
            cost,
            mana_pool: Box::new(self.players[seat].mana_pool.clone()),
            can_auto_pay: can_auto,
            mana_abilities: self.mana_ability_actions(seat),
        });
        Ok(())
    }

    /// Whether the player can pay `cost` from the pool and mana abilities, including ones that
    /// sacrifice their source. This decides whether a spell is castable.
    pub(crate) fn can_afford(&self, seat: usize, cost: &ManaCost) -> bool {
        let sources = self.mana_sources(seat, SourceUse::AnyManaAbility, &[]);
        plan_payment(&self.players[seat].mana_pool, &sources, cost).is_some()
    }

    /// Whether auto pay can pay `cost` by tapping sources only. It never sacrifices a permanent.
    pub(crate) fn can_auto_pay(&self, seat: usize, cost: &ManaCost) -> bool {
        let sources = self.mana_sources(seat, SourceUse::TapOnly, &[]);
        plan_payment(&self.players[seat].mana_pool, &sources, cost).is_some()
    }

    /// The player's untapped mana sources whose only costs fit `usage` and whose effects only add
    /// mana. A source that `targeted` names is marked to be tapped last, because tapping it moves
    /// it to a new group and the target would be lost.
    pub(crate) fn mana_sources(
        &self,
        seat: usize,
        usage: SourceUse,
        targeted: &[TargetChoice],
    ) -> Vec<ManaSource> {
        let mut sources = Vec::new();
        for g in &self.battlefield.groups {
            if g.state.controller.0 != seat || !self.can_pay_tap_cost(g) {
                continue;
            }
            let Some(def) = self.get_card_def(&g.state.kind) else {
                continue;
            };
            for ab in &def.active_face(&g.state).abilities {
                let Ability::Activated {
                    costs,
                    effects,
                    is_mana_ability: true,
                    ..
                } = ab
                else {
                    continue;
                };
                let costs_fit = costs.iter().all(|c| match usage {
                    SourceUse::TapOnly => matches!(c, Cost::Tap),
                    SourceUse::AnyManaAbility => matches!(c, Cost::Tap | Cost::SacrificeSelf),
                });
                if !costs_fit || !costs.contains(&Cost::Tap) {
                    continue;
                }
                let [Effect::AddMana { mana, .. }] = effects.as_slice() else {
                    continue;
                };
                let mana = match mana {
                    ManaProduction::Fixed(cost) => SourceMana::Fixed(cost.clone()),
                    ManaProduction::Flexible {
                        amount,
                        options,
                        mode,
                    } => {
                        let context = self.ability_context(g.id, &g.state);
                        let amount = self.eval_context_value(amount, &context);
                        let Some(amount) = amount.to_usize().and_then(|n| u32::try_from(n).ok())
                        else {
                            continue;
                        };
                        // All the mana must be one color: the plan could mix colors, so leave
                        // such a source to the player.
                        if *mode == ChoiceMode::Same && amount > 1 && options.len() > 1 {
                            continue;
                        }
                        SourceMana::Choice {
                            amount,
                            options: options.clone(),
                        }
                    }
                };
                sources.push(ManaSource {
                    group: g.id,
                    qty: g.qty.clone(),
                    mana,
                    keep_untapped: targeted.contains(&TargetChoice::Object(g.id)),
                });
                break;
            }
        }
        sources
    }

    /// Taps the player's mana sources to pay `cost`, then pays it from the pool.
    pub(crate) fn auto_pay_mana(
        &mut self,
        seat: usize,
        cost: &ManaCost,
        targeted: &[TargetChoice],
    ) -> Result<(), DecisionError> {
        let sources = self.mana_sources(seat, SourceUse::TapOnly, targeted);
        let plan = plan_payment(&self.players[seat].mana_pool, &sources, cost)
            .ok_or_else(|| DecisionError::InvalidDecision("Could not pay mana cost".to_string()))?;
        for tap in plan.taps {
            let new_split_id = self.gen_group_id();
            let mut split = self
                .battlefield
                .split_off(tap.group, &Qty::ONE, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(tap.group.0))?;
            split.state.tapped = true;
            // A land the spell targets keeps its group, pinned, so the target stays legal.
            // Every other land joins the pile of its tapped copies.
            let targeted_land = targeted.contains(&TargetChoice::Object(tap.group));
            let keep_id = split.id;
            self.battlefield
                .insert(split.state, Qty::ONE, targeted_land, keep_id);
            for color in tap.mana {
                self.players[seat].mana_pool.add(color, &Qty::ONE);
            }
        }
        if !self.players[seat].mana_pool.pay(cost) {
            return Err(DecisionError::InvalidDecision(
                "Could not pay mana cost".to_string(),
            ));
        }
        Ok(())
    }

    /// The name of the adventure half of a card, when the adventure was cast (rule 715.3).
    pub(crate) fn adventure_face_name(&self, card_id: &str, as_adventure: bool) -> Option<String> {
        if !as_adventure {
            return None;
        }
        self.catalog
            .get(card_id)
            .and_then(|def| def.faces.get(1).map(|f| f.name.clone()))
    }

    pub(crate) fn put_spell_on_stack(
        &mut self,
        seat: usize,
        spell_group_id: GroupId,
        targets: Vec<TargetChoice>,
    ) -> Result<(), DecisionError> {
        self.cast_checkpoint = None;
        let new_split_id = self.gen_group_id();
        let is_flashback = self
            .pending_cast
            .as_ref()
            .map(|p| p.is_flashback)
            .unwrap_or(false);
        let is_exile = self.exile.find(spell_group_id).is_some();
        let (split_group, from_zone) = if is_flashback {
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

        let mut stack_state = split_group.state;
        stack_state.targets = targets;
        if let Some(ref pending) = self.pending_cast {
            stack_state.chosen_modes = pending.chosen_modes.clone();
            stack_state.x_value = pending.x_value.clone();
            stack_state.cast_with_flashback = pending.is_flashback;
            stack_state.kicker_paid = pending.kicker_paid;
            stack_state.current_face = pending.face_index.unwrap_or(0);
            stack_state.is_fused = pending.is_fused;
            stack_state.half_chosen = !pending.is_fused;
            stack_state.on_an_adventure = false;
            stack_state.cast_prototyped = pending.is_prototyped;
            if let Some(def) = self.catalog.get(&card_id) {
                if def.layout == mtg_ir::CardLayout::Adventure && pending.face_index == Some(1) {
                    stack_state.cast_as_adventure = true;
                }
            }
        }

        let stack_cast_as_adventure = stack_state.cast_as_adventure;
        let new_gid = self.gen_group_id();
        self.stack
            .push_top(Group::new(new_gid, Qty::ONE, stack_state));
        self.trigger_ward(new_gid);
        self.stack_just_resolved = false;

        self.consecutive_passes = 0;
        self.priority_player = Some(self.active_player);
        let face_name = self.adventure_face_name(&card_id, stack_cast_as_adventure);
        self.log_events.push(LogEvent::CastSpell {
            seat,
            card_id: card_id.clone(),
            face_name,
        });
        self.players[seat].spells_cast_this_turn += 1;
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

    pub(crate) fn finish_activation(
        &mut self,
        seat: usize,
        group_id: GroupId,
        ability_index: usize,
        qty: Qty,
        targets: Vec<TargetChoice>,
    ) -> Result<(), DecisionError> {
        if let Some(ref mut pending) = self.pending_cast {
            pending.chosen_targets = targets.clone();
        }
        let group = self
            .battlefield
            .find(group_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        if group.qty < qty {
            return Err(DecisionError::InsufficientQuantity);
        }
        let def = self
            .get_card_def(&group.state.kind)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        let ability = def
            .face
            .abilities
            .get(ability_index)
            .ok_or_else(|| DecisionError::InvalidDecision("Ability not found".to_string()))?;
        let Ability::Activated {
            costs,
            effects,
            is_mana_ability,
            restrictions,
        } = ability.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not an activated ability".to_string(),
            ));
        };

        // Split off qty for this activation
        let new_split_id = self.gen_group_id();
        let mut split_group = self
            .battlefield
            .split_off(group_id, &qty, new_split_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
        let source_snapshot = ObjectSnapshot {
            old_group_id: group_id,
            state: split_group.state.clone(),
            zone: ZoneId::Battlefield,
        };

        let mut mana_cost = ManaCost::default();
        let mut sacrificed = false;

        // Track activation on this permanent
        *split_group
            .state
            .activations_this_turn
            .entry(ability_index)
            .or_insert(0) += 1;

        for cost in &costs {
            match cost {
                Cost::Tap => {
                    split_group.state.tapped = true;
                }
                Cost::Loyalty(delta) => {
                    split_group.state.loyalty_activated_this_turn = true;
                    let current = split_group
                        .state
                        .counters
                        .get(&CounterKind::Loyalty)
                        .cloned()
                        .unwrap_or(Qty::ZERO);
                    if *delta >= 0 {
                        split_group
                            .state
                            .counters
                            .insert(CounterKind::Loyalty, &current + &Qty::Small(*delta));
                    } else {
                        let minus = -*delta;
                        split_group
                            .state
                            .counters
                            .insert(CounterKind::Loyalty, &current - &Qty::Small(minus));
                    }
                }
                Cost::SacrificeSelf => {
                    sacrificed = true;
                }
                Cost::Sacrifice { filter, .. } => {
                    let match_id = self
                        .battlefield
                        .groups
                        .iter()
                        .find(|g| {
                            g.state.controller.0 == seat
                                && self.matches_filter_static(g, filter, seat)
                        })
                        .map(|g| g.id)
                        .ok_or_else(|| {
                            DecisionError::InvalidDecision("No sacrifice target".to_string())
                        })?;

                    let sac_split_id = self.gen_group_id();
                    let sac_group = self
                        .battlefield
                        .split_off(match_id, &Qty::ONE, sac_split_id)
                        .ok_or(DecisionError::ObjectNotFound(match_id.0))?;
                    self.lki
                        .record(match_id, sac_group.state.clone(), ZoneId::Battlefield);
                    let new_gid = self.gen_group_id();
                    self.players[seat].graveyard.push_top(Group::new(
                        new_gid,
                        Qty::ONE,
                        sac_group.state,
                    ));
                }
                Cost::PayLife(val) => {
                    if let Value::Fixed(q) = val {
                        self.players[seat].life -= q;
                    }
                }
                Cost::Mana(mc) => {
                    mana_cost.generic += mc.generic;
                    mana_cost.white += mc.white;
                    mana_cost.blue += mc.blue;
                    mana_cost.black += mc.black;
                    mana_cost.red += mc.red;
                    mana_cost.green += mc.green;
                    mana_cost.colorless += mc.colorless;
                }
                Cost::Crew(power) => {
                    let mut needed = *power as i32;
                    let mut to_tap: Vec<(GroupId, Qty)> = Vec::new();
                    for g in &self.battlefield.groups {
                        if needed <= 0 {
                            break;
                        }
                        if g.state.controller.0 == seat && !g.state.tapped {
                            let chars = self.compute_characteristics(g);
                            if chars.card_types.contains(&CardType::Creature) {
                                if let Some(p) = chars.power {
                                    if p > 0 {
                                        let count = ((needed + p - 1) / p) as i64;
                                        let avail = g.qty.to_i64().unwrap_or(1);
                                        let take = count.min(avail);
                                        to_tap.push((g.id, Qty::Small(take)));
                                        needed -= p * (take as i32);
                                    }
                                }
                            }
                        }
                    }
                    for (gid, qty) in to_tap {
                        self.modify_battlefield_state(gid, &qty, |s| s.tapped = true);
                        self.game_events.push(crate::events::GameEvent {
                            kind: crate::events::GameEventKind::BecomesTapped { object: gid },
                            qty,
                        });
                    }
                    self.game_events.push(crate::events::GameEvent {
                        kind: crate::events::GameEventKind::Crew { vehicle: group_id },
                        qty: Qty::ONE,
                    });
                }
                Cost::DiscardCard(_) | Cost::Kicker(_) | Cost::Flashback(_) => {}
            }
        }

        if sacrificed {
            self.lki
                .record(group_id, split_group.state.clone(), ZoneId::Battlefield);
            let new_gid = self.gen_group_id();
            self.players[seat].graveyard.push_top(Group::new(
                new_gid,
                qty.clone(),
                split_group.state,
            ));
        } else {
            let keep_id = split_group.id;
            self.battlefield
                .insert(split_group.state, qty.clone(), false, keep_id);
        }

        let pending_activation = PendingActivation {
            source_group_id: group_id,
            ability_index,
            qty: qty.clone(),
            ability: Ability::Activated {
                costs,
                effects,
                is_mana_ability,
                restrictions,
            },
            source_snapshot,
            chosen_modes: self
                .pending_cast
                .as_ref()
                .map(|p| p.chosen_modes.clone())
                .unwrap_or_default(),
            x_value: self.pending_cast.as_ref().and_then(|p| p.x_value.clone()),
        };

        if let Some(ref mut pending) = self.pending_cast {
            pending.cost = mana_cost;
            pending.activation = Some(pending_activation);
        } else {
            self.pending_cast = Some(PendingCast {
                seat,
                spell_group_id: group_id,
                chosen_targets: targets,
                chosen_modes: Vec::new(),
                x_value: None,
                is_flashback: false,
                kicker_paid: false,
                sacrifice_done: false,
                alternative_cost: None,
                cost: mana_cost,
                activation: Some(pending_activation),
                face_index: None,
                is_fused: false,
                is_prototyped: false,
            });
        }

        self.continue_payment()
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
        };

        let mut stack_state = ObjectState::new_ability(ab_on_stack, PlayerId(seat));
        stack_state.targets = targets;
        stack_state.chosen_modes = activation.chosen_modes;
        stack_state.x_value = activation.x_value;

        let new_gid = self.gen_group_id();
        self.stack
            .push_top(Group::new(new_gid, activation.qty.clone(), stack_state));
        self.trigger_ward(new_gid);
        self.stack_just_resolved = false;
        self.consecutive_passes = 0;
        self.priority_player = Some(self.active_player);
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::AbilityActivated {
                source: activation.source_group_id,
                is_mana: false,
            },
            qty: activation.qty,
        });
        Ok(())
    }
}
