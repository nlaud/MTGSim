use crate::decision::{Decision, PriorityAction};
use crate::decision::{DecisionError, DecisionRequest};
use crate::facedown::FACE_DOWN_NAME;
use crate::game::{Game, LogEvent, PendingActivation, PendingCast};
use crate::mana_payment::{
    ManaSource, SourceMana, combine_mana_abilities, plan_payment, unpaid_part,
};
use crate::mana_pool::ManaPool;
use crate::object::{
    AbilityKind, AbilityOnStack, Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice,
};
use crate::qty::Qty;
use crate::turn::Step;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::cost::Cost;
use mtg_ir::filter::Filter;
use mtg_ir::mana::ManaCost;
use mtg_ir::mana_production::{ChoiceMode, ManaProduction};
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};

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
                // A parsed mode lists the targets of its effects in `targets` too, and a
                // target is asked for once.
                let mut specs: Vec<TargetSpec> = mode.targets.clone();
                for spec in mode.effects.iter().filter_map(|e| e.target_spec()) {
                    if !specs.contains(spec) {
                        specs.push(spec.clone());
                    }
                }
                self.targets_choosable(seat, None, &specs)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// One slot per target `seat` must choose for these target specs. A spec that asks for
    /// several targets gives several slots (rule 115.1d), and a "for each opponent" spec gives
    /// one slot for each opponent (rule 115.1c).
    pub(crate) fn expand_target_slots(
        &self,
        seat: usize,
        specs: Vec<TargetSpec>,
    ) -> Vec<TargetSpec> {
        let mut slots = Vec::new();
        for spec in TargetSpec::into_slots(specs) {
            if let TargetFilter::PerOpponent(inner) = &spec.filter {
                for other_seat in 0..self.players.len() {
                    if other_seat == seat {
                        continue;
                    }
                    slots.push(TargetSpec::single(match &**inner {
                        TargetFilter::Permanent(f) => TargetFilter::Permanent(Filter::And(vec![
                            f.clone(),
                            Filter::ControlledByPlayer(other_seat),
                        ])),
                        other => other.clone(),
                    }));
                }
            } else {
                slots.push(spec);
            }
        }
        slots
    }

    /// Whether `seat` can choose a legal target for every slot of these target specs. The
    /// targets that answer one use of the word "target" must all be different, so a spec
    /// for two targets needs two legal choices (rule 601.2c).
    pub(crate) fn targets_choosable(
        &self,
        seat: usize,
        source: Option<GroupId>,
        specs: &[TargetSpec],
    ) -> bool {
        // A "for each opponent" spec asks for a target of each opponent that has one.
        let asked: Vec<TargetSpec> = specs
            .iter()
            .filter(|spec| !matches!(spec.filter, TargetFilter::PerOpponent(_)))
            .cloned()
            .collect();
        let slots = self.expand_target_slots(seat, asked);
        let groups = TargetSpec::slot_groups(&slots);
        for (index, slot) in slots.iter().enumerate() {
            // An "up to" slot may stay empty (rule 115.6).
            if slot.up_to || (index > 0 && groups[index - 1] == groups[index]) {
                continue;
            }
            let needed = groups.iter().filter(|g| **g == groups[index]).count();
            let choices = self.get_legal_target_choices_from(seat, &slot.filter, source);
            if self.distinct_targets_available(&choices, needed) < needed {
                return false;
            }
        }
        true
    }

    /// How many different objects and players these choices offer, counted up to `needed`. A
    /// counted pile holds that many equal objects, and each is a target of its own, so one use
    /// of the word "target" may take several objects of one pile (rule 601.2c).
    pub(crate) fn distinct_targets_available(
        &self,
        choices: &[TargetChoice],
        needed: usize,
    ) -> usize {
        let mut total = 0usize;
        for choice in choices {
            total += match choice {
                TargetChoice::Player(_) => 1,
                TargetChoice::Object(gid) => self.objects_in_pile(*gid, needed),
            };
            if total >= needed {
                return total;
            }
        }
        total
    }

    /// How many objects the pile `gid` holds, wherever it is, counted up to `cap`.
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

    /// The generic mana a "costs {X} less" static ability takes off a spell.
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
                ContinuousModification::CostReductionGeneric(value) => {
                    if rec.controller == seat || rec.filter.is_none() {
                        reductions.generic +=
                            self.generic_reduction(value, rec.controller, rec.source);
                    }
                }
                _ => {}
            }
        }

        // The card being cast: its own cost changes, and which spells the filters of other
        // permanents' cost changes apply to.
        let cast_def = card_id.and_then(|id| self.catalog.get(id));
        let cast_face = cast_def
            .as_ref()
            .zip(card_id)
            .map(|(def, id)| self.cast_face(def, id));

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
                        ContinuousModification::CostReductionGeneric(value) => {
                            // The spell being cast is not on the battlefield, so "creatures you
                            // control" is read from the caster's side.
                            reductions.generic += self.generic_reduction(value, seat, GroupId(0));
                        }
                        _ => {}
                    }
                }
            }
        }

        // 3. Static abilities on battlefield
        for g in &self.battlefield.groups {
            let ctrl = self.effective_controller(g);
            // Each permanent of a pile changes the cost.
            let copies = g.copies() as u32;
            if self.has_card_def(&g.state.kind) {
                for ab in &self.abilities_in_play(g) {
                    if let Ability::Static(sa) = ab {
                        if let Some(ref cond) = sa.condition
                            && !self.cost_condition_holds(cond, ctrl, targets)
                        {
                            continue;
                        }
                        // "Soldier spells you cast cost {1} less": the filter is about the
                        // spell being cast, when it is known.
                        let applies = match (card_id, cast_face, &sa.filter) {
                            (Some(id), Some(face), filter)
                                if !matches!(filter, Filter::SelfRef) =>
                            {
                                self.spell_matches(
                                    id,
                                    filter,
                                    face,
                                    &face.colors(),
                                    ctrl == seat,
                                    x_val,
                                    g.state.chosen.as_ref(),
                                )
                            }
                            _ => true,
                        };
                        if !applies {
                            continue;
                        }
                        for m in &sa.modifications {
                            match m {
                                ContinuousModification::CostIncrease(mc) => {
                                    increases = increases.add(&mc.times(copies));
                                }
                                ContinuousModification::CostReduction(mc) => {
                                    if ctrl == seat {
                                        reductions = reductions.add(&mc.times(copies));
                                    }
                                }
                                ContinuousModification::CostReductionGeneric(value) => {
                                    if ctrl == seat {
                                        let each = self.generic_reduction(value, ctrl, g.id);
                                        reductions.generic = reductions
                                            .generic
                                            .saturating_add(each.saturating_mul(copies));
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
        if let (Some(id), Some(face)) = (card_id, cast_face)
            && self.spends_mana_as_any_type(seat, id, face, x_val)
        {
            total = total.payable_with_any_type();
        }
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

    /// The mana cost a pending spell cast starts from, before X, kicker and cost changes.
    fn spell_base_cost(
        def: &crate::catalog::CardDef,
        active_face: &mtg_ir::card_face::CardFace,
        pending: &PendingCast,
    ) -> ManaCost {
        if let Some(ref alt) = pending.alternative_cost {
            alt.clone()
        } else if pending.is_fused && def.faces.len() >= 2 {
            match (&def.faces[0].mana_cost, &def.faces[1].mana_cost) {
                (Some(l), Some(r)) => l.add(r),
                (Some(l), None) => l.clone(),
                (None, Some(r)) => r.clone(),
                (None, None) => ManaCost::default(),
            }
        } else if pending.is_flashback {
            active_face
                .alternative_costs
                .iter()
                .find_map(|c| match c {
                    Cost::Flashback(mc) => Some(mc.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| active_face.mana_cost.clone().unwrap_or_default())
        } else if pending.is_prototyped && def.faces.len() >= 2 {
            def.faces[1].mana_cost.clone().unwrap_or_default()
        } else {
            active_face.mana_cost.clone().unwrap_or_default()
        }
    }

    /// The face a card has while it is cast: the chosen face or half, or the plain 2/2 of a
    /// spell cast face down (rules 601.3e and 708.2). Outside a cast of the card, its main face.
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

    /// What each way to cast a card costs now, with every cost change in effect (rule 601.2f),
    /// so the player sees the price of each choice before making it.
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
            form.kicker_paid = opt.is_kicked;
            if opt.is_alternative {
                form.alternative_cost = opt.mana_cost.clone();
            }
            self.pending_cast = Some(form);
            opt.cost_now = self
                .pending_cast
                .as_ref()
                .and_then(|p| self.pending_spell_cost(p, 0));
        }
        self.pending_cast = Some(saved);
    }

    /// The mana a pending spell cast costs for X, with every cost change in effect.
    fn pending_spell_cost(&self, pending: &PendingCast, x: u32) -> Option<ManaCost> {
        let seat = pending.seat;
        let group_id = pending.spell_group_id;
        let player = &self.players[seat];
        let group = if pending.is_flashback {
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
        let def = self.catalog.get(card_id)?;
        let fd_face;
        let active_face = if pending.face_down {
            fd_face = crate::facedown::face_down_card_face();
            &fd_face
        } else if pending.is_fused && def.faces.len() >= 2 {
            &def.face
        } else {
            def.faces
                .get(pending.face_index.unwrap_or(0))
                .unwrap_or(&def.face)
        };
        let base = Self::spell_base_cost(&def, active_face, pending)
            .add(&self.commander_tax_cost(group_id));
        let kicker = Self::spell_kicker_cost(active_face, pending);
        Some(self.compute_spell_cost_for(seat, &base, Some(card_id), x, kicker.as_ref(), None))
    }

    /// The kicker cost a pending spell cast pays, when it is kicked.
    fn spell_kicker_cost(
        active_face: &mtg_ir::card_face::CardFace,
        pending: &PendingCast,
    ) -> Option<ManaCost> {
        if !pending.kicker_paid {
            return None;
        }
        active_face.additional_costs.iter().find_map(|c| match c {
            Cost::Kicker(mc) => Some(mc.clone()),
            _ => None,
        })
    }

    /// The largest X that the seat asked for X can pay for by tapping its mana sources and
    /// spending its pool, or `None` when no cast is asking for X.
    ///
    /// A bot uses it to bound an announcement that the engine leaves unbounded (rule 107.3).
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
        let affordable = |x: u32| cost_for(x).is_some_and(|c| self.can_afford(seat, &c));
        if !affordable(0) {
            return Some(0);
        }
        // Paying is monotone in X, so double until X no longer fits, then bisect.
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

    /// Pays for the ability being activated once its targets are chosen, wherever its source is.
    fn finish_pending_activation(
        &mut self,
        seat: usize,
        targets: Vec<TargetChoice>,
    ) -> Result<(), DecisionError> {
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

    pub(crate) fn advance_cast(&mut self, seat: usize) -> Result<(), DecisionError> {
        let pending = self
            .pending_cast
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;

        if let Some(ref activation) = pending.activation {
            // It's an activated ability
            if let Some(modes) = activation.ability.modal_modes() {
                if !pending.modes_chosen {
                    let (_, max_m) = modes.min_max_for(false);
                    if max_m > 0 {
                        self.pending_request = Some(self.mode_request(
                            seat,
                            pending.spell_group_id,
                            modes,
                            false,
                            true,
                        ));
                        return Ok(());
                    }
                }
            }

            if activation.ability.has_x() && pending.x_value.is_none() {
                let asker = self.ability_asker(
                    activation.source_snapshot.old_group_id,
                    &activation.source_snapshot.state,
                    &activation.ability,
                    &pending.chosen_modes,
                );
                self.pending_request = Some(DecisionRequest::ChooseX {
                    seat,
                    spell_group_id: pending.spell_group_id,
                    min: Qty::ZERO,
                    max: None,
                    cancellable: true,
                    source_name: asker.source_name,
                    text: asker.text,
                    pays_life: false,
                });
                return Ok(());
            }

            let targets = self.expand_target_slots(
                seat,
                activation.ability.targets_for_modes(&pending.chosen_modes),
            );
            if !pending.targets_chosen
                && !targets.is_empty()
                && pending.chosen_targets.len() < targets.len()
            {
                let mut legal_choices = Vec::new();
                for spec in &targets {
                    legal_choices.push(self.get_legal_target_choices_from(
                        seat,
                        &spec.filter,
                        Some(pending.spell_group_id),
                    ));
                }
                let asker = self.ability_asker(
                    activation.source_snapshot.old_group_id,
                    &activation.source_snapshot.state,
                    &activation.ability,
                    &pending.chosen_modes,
                );
                let group_id = pending.spell_group_id;
                let request = self.targets_request(
                    seat,
                    group_id,
                    targets,
                    legal_choices,
                    true,
                    crate::target_choice::Asker {
                        source_name: asker.source_name,
                        text: asker.text,
                    },
                );
                self.pending_request = Some(request);
                return Ok(());
            }

            let targets = pending.chosen_targets.clone();
            return self.finish_pending_activation(seat, targets);
        }

        // Spell cast
        let group_id = pending.spell_group_id;
        let is_flashback = pending.is_flashback;
        let group = if is_flashback {
            self.players[seat].graveyard.find(group_id)
        } else if let Some(g) = self.exile.find(group_id) {
            Some(g)
        } else if let Some(g) = self.command.find(group_id) {
            Some(g)
        } else if let Some(g) = self.players[seat].hand.find(group_id) {
            Some(g)
        } else {
            self.players[seat].library.find(group_id)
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
        let group_owner = group.state.owner.0;
        let def = self
            .catalog
            .get(&card_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

        // 0. Check face choice
        if pending.face_index.is_none() {
            let mut options = crate::multiface::available_face_options(
                &def,
                seat,
                is_flashback,
                group.state.on_an_adventure,
            );
            // The copy of a prepare spell is cast as the prepare spell and nothing else
            // (rule 723.3c).
            if group.state.prepare_copy && def.faces.len() > 1 {
                let spell = &def.faces[1];
                options = vec![crate::decision::FaceOption {
                    face_index: 1,
                    name: spell.name.clone(),
                    mana_cost: spell.mana_cost.clone(),
                    is_land: false,
                    is_fused: false,
                    is_prototyped: false,
                    is_kicked: false,
                    is_alternative: false,
                    is_face_down: false,
                    is_mutate: false,
                    is_arrangement: false,
                    is_timestamp_order: false,
                    is_sticker_keeper: false,
                    cost_now: None,
                }];
            }
            let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
            let is_active = seat == self.active_player;
            let stack_empty = self.stack.runs.is_empty();

            // From among face-down exiled cards, only a spell with the qualities the effect
            // names may be cast (rule 406.3b).
            let face_down_exile = group.state.face_down
                && group.state.may_cast_by != Some(seat)
                && self.exile.find(group_id).is_some();

            let options: Vec<_> = options
                .into_iter()
                .filter(|opt| {
                    if face_down_exile {
                        let allowed = if opt.is_face_down {
                            self.may_cast_from_face_down_exile(
                                seat,
                                &def.card_id,
                                &crate::facedown::face_down_card_face(),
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
                            )
                            .is_empty();
                    }
                    if def.layout == mtg_ir::CardLayout::ModalDfc {
                        if opt.is_land {
                            return !is_flashback
                                && !group.state.on_an_adventure
                                && main_phase
                                && is_active
                                && stack_empty
                                && self.lands_played_this_turn < self.land_plays_allowed(seat);
                        }
                        let face = def.faces.get(opt.face_index).unwrap_or(&def.face);
                        let is_instant = face.is_instant() || face.has_flash();
                        let timing_ok = is_instant || (main_phase && is_active && stack_empty);
                        if !timing_ok {
                            return false;
                        }
                        let can_afford = if let Some(ref cost) = opt.mana_cost {
                            let total_cost =
                                self.compute_spell_cost(seat, cost, Some(&card_id), 0, None);
                            self.can_afford_spell(seat, &total_cost, Some(&card_id))
                        } else {
                            let can_base = face.mana_cost.as_ref().is_some_and(|c| {
                                let total_cost =
                                    self.compute_spell_cost(seat, c, Some(&card_id), 0, None);
                                self.can_afford_spell(seat, &total_cost, Some(&card_id))
                            });
                            let can_alt = face.alternative_costs.iter().any(|c| match c {
                                Cost::Mana(mc) => {
                                    let total_cost =
                                        self.compute_spell_cost(seat, mc, Some(&card_id), 0, None);
                                    self.can_afford_spell(seat, &total_cost, Some(&card_id))
                                }
                                _ => false,
                            });
                            can_base || can_alt
                        };
                        if !can_afford {
                            return false;
                        }
                        if let Some(modes) = face.modal_modes() {
                            if self.legal_mode_indices(seat, modes).len() < modes.min_max().0 {
                                return false;
                            }
                        }
                        let targets_ok = if face.modal_modes().is_some() {
                            true
                        } else {
                            self.targets_choosable(seat, None, &face.spell_targets_owned())
                        };
                        if !targets_ok {
                            return false;
                        }
                        for cost in &face.additional_costs {
                            if let Cost::Sacrifice { filter, count } = cost {
                                if !self.can_pay_sacrifice(seat, group.id, filter, count) {
                                    return false;
                                }
                            }
                        }
                        true
                    } else if opt.is_face_down {
                        // The spell has none of the card's targets or types (rule 708.2), so
                        // only its own timing counts, which an effect that casts it ignores.
                        let fd_face = crate::facedown::face_down_card_face();
                        let (prohibited, flash_allowed) =
                            self.cast_permissions(seat, &def.card_id, &fd_face);
                        !prohibited
                            && (self.pending_resolution.is_some()
                                || flash_allowed
                                || (main_phase && is_active && stack_empty))
                    } else {
                        let faces: Vec<&mtg_ir::card_face::CardFace> = if opt.is_fused {
                            def.faces.iter().collect()
                        } else {
                            vec![def.faces.get(opt.face_index).unwrap_or(&def.face)]
                        };
                        faces.iter().all(|face| {
                            face.modal_modes().is_some()
                                || self.targets_choosable(seat, None, &face.spell_targets_owned())
                        })
                    }
                })
                .collect();
            if options.len() > 1 {
                let mut options = options;
                self.price_face_options(&mut options);
                self.pending_request = Some(DecisionRequest::ChooseFace {
                    seat,
                    spell_group_id: group_id,
                    options,
                    cancellable: true,
                });
                return Ok(());
            } else if let Some(opt) = options.first() {
                if opt.is_land {
                    self.pending_cast = None;
                    self.cast_checkpoint = None;
                    self.release_pins();
                    return self.execute_play_land(seat, group_id, opt.face_index);
                }
                if let Some(ref mut p) = self.pending_cast {
                    p.face_index = Some(opt.face_index);
                    p.is_fused = opt.is_fused;
                    p.is_prototyped = opt.is_prototyped;
                    p.face_down = opt.is_face_down;
                    p.mutate = opt.is_mutate;
                    p.kicker_paid = opt.is_kicked;
                    if opt.is_alternative {
                        p.alternative_cost = opt.mana_cost.clone();
                    }
                }
            } else {
                return Err(DecisionError::InvalidDecision(
                    "No legal face to cast or play".to_string(),
                ));
            }
        }

        let pending = self
            .pending_cast
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending cast".to_string()))?;
        let chosen_face_idx = pending.face_index.unwrap_or(0);
        let is_fused = pending.is_fused;

        let fd_face;
        let active_face = if pending.face_down {
            fd_face = crate::facedown::face_down_card_face();
            &fd_face
        } else if is_fused && def.faces.len() >= 2 {
            &def.face
        } else {
            def.faces.get(chosen_face_idx).unwrap_or(&def.face)
        };

        let cancellable = self.pending_resolution.is_none();
        // 1. Check modes
        if let Some(modes) = active_face.modal_modes() {
            if !pending.modes_chosen {
                // Whether the spell is kicked is known before its modes are chosen (rule 601.2b).
                let (_, max_m) = modes.min_max_for(pending.kicker_paid);
                if max_m > 0 {
                    self.pending_request = Some(self.mode_request(
                        seat,
                        group_id,
                        modes,
                        pending.kicker_paid,
                        cancellable,
                    ));
                    return Ok(());
                }
            }
        }

        // 2. Check X value (rule 107.3b: alternative cost without X caps X at 0)
        if active_face.has_x() && pending.x_value.is_none() {
            let max = if pending.alternative_cost.as_ref().is_some_and(|c| c.x == 0)
                && active_face.mana_cost.as_ref().is_some_and(|mc| mc.x > 0)
            {
                Some(Qty::ZERO)
            } else {
                None
            };
            let asker = Self::spell_asker(&def, active_face, is_fused, &pending.chosen_modes);
            self.pending_request = Some(DecisionRequest::ChooseX {
                seat,
                spell_group_id: group_id,
                min: Qty::ZERO,
                max,
                cancellable,
                source_name: asker.source_name,
                text: asker.text,
                pays_life: false,
            });
            return Ok(());
        }

        // 3. Check targets
        let raw_targets = if pending.mutate {
            vec![Self::mutate_target_spec(group_owner)]
        } else if is_fused && def.faces.len() >= 2 {
            let mut t = def.faces[0].targets_for_modes(&pending.chosen_modes);
            t.extend(def.faces[1].targets_for_modes(&pending.chosen_modes));
            t
        } else {
            active_face.targets_for_modes(&pending.chosen_modes)
        };
        let targets = self.expand_target_slots(seat, raw_targets);

        if !pending.targets_chosen
            && !targets.is_empty()
            && pending.chosen_targets.len() < targets.len()
        {
            let mut legal_choices = Vec::new();
            for spec in &targets {
                legal_choices.push(self.get_legal_target_choices(seat, &spec.filter));
            }
            let asker = Self::spell_asker(&def, active_face, is_fused, &pending.chosen_modes);
            let request = self.targets_request(
                seat,
                group_id,
                targets,
                legal_choices,
                cancellable,
                crate::target_choice::Asker {
                    source_name: asker.source_name,
                    text: asker.text,
                },
            );
            self.pending_request = Some(request);
            return Ok(());
        }

        // 3b. Divide the amount among the targets (rule 601.2d)
        if !pending.division.is_empty() {
        } else if !targets.is_empty() {
            let asker = Self::spell_asker(&def, active_face, is_fused, &pending.chosen_modes);
            if let Some(request) =
                self.division_request(seat, active_face, asker.source_name, asker.text)
            {
                self.pending_request = Some(request);
                return Ok(());
            }
        }

        // 4. Check sacrifice cost
        if !pending.sacrifice_done {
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
                    let asker =
                        Self::spell_asker(&def, active_face, is_fused, &pending.chosen_modes);
                    self.pending_request = Some(DecisionRequest::ChooseSacrifice {
                        seat,
                        filter: filter.clone(),
                        count: count_qty,
                        options,
                        cancellable,
                        source_name: asker.source_name,
                        text: asker.text,
                    });
                    return Ok(());
                }
            }
        }

        // 4b. Cards of the graveyard that the player may exile as a cost.
        if pending.exile_cost.is_none() {
            for cost in &active_face.additional_costs {
                if let Cost::MayExileFromGraveyard { filter, max } = cost {
                    let options = self.exile_cost_options(seat, group_id, filter);
                    if options.is_empty() {
                        break;
                    }
                    let asker =
                        Self::spell_asker(&def, active_face, is_fused, &pending.chosen_modes);
                    self.pending_request = Some(DecisionRequest::ChooseGraveyardCards {
                        seat,
                        object: group_id,
                        options,
                        max: *max,
                        cost: true,
                        cancellable,
                        source_name: asker.source_name,
                        // The card keeps no text for its costs, so none is shown rather than
                        // the text of an ability that does not ask.
                        text: String::new(),
                    });
                    return Ok(());
                }
            }
        }

        // 5. Total cost determination (Rule 601.2f)
        // A commander cast from the command zone costs more for each earlier cast (rule 903.8).
        let base_cost = Self::spell_base_cost(&def, active_face, pending)
            .add(&self.commander_tax_cost(group_id));
        let mut kicker_cost = Self::spell_kicker_cost(active_face, pending);
        // Modes with a cost add it to the cost of the spell (rule 700.2h).
        if let Some(modes) = active_face.modal_modes()
            && let Some(extra) = Self::chosen_mode_costs(modes, &pending.chosen_modes)
        {
            kicker_cost = Some(match kicker_cost {
                Some(k) => k.add(&extra),
                None => extra,
            });
        }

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
            kicker_cost.as_ref(),
            Some(&pending.chosen_targets),
        );
        // A copy cast while an effect resolves can cost nothing (rule 707.12).
        let total_cost = if self.copy_cast_is_free() {
            ManaCost::default()
        } else {
            total_cost
        };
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
            pending.targets_chosen = true;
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
        let before_pool = self.players[seat].mana_pool.total();
        let cost = pending.cost.clone();
        // Phyrexian symbols that the pool does not cover wait for the player to pay them.
        let spell = self.pending_cast_spell_state(&pending);
        let pool_covers = self
            .spendable_pool(seat, spell.as_ref())
            .pay_with_life(&cost)
            == Some(0);
        if pool_covers && self.pay_pool_for(seat, &cost, spell.as_ref()).is_some() {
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
            if self.pending_resolution.is_some() {
                self.continue_resolution();
                self.release_pins();
            }
            self.after_copy_cast(seat);
            return Ok(());
        }
        let can_auto = self.can_auto_pay(seat, &cost, spell.as_ref());
        self.pending_request = Some(DecisionRequest::PayMana {
            seat,
            remaining: unpaid_part(&self.spendable_pool(seat, spell.as_ref()), &cost),
            cost,
            mana_pool: Box::new(self.players[seat].mana_pool.clone()),
            can_auto_pay: can_auto,
            mana_abilities: self.mana_ability_actions(seat),
            cancellable: self.pending_resolution.is_none(),
        });
        Ok(())
    }

    /// Whether the player can pay `cost` from the pool and mana abilities, including ones that
    /// sacrifice their source. This decides whether a spell is castable.
    pub(crate) fn can_afford(&self, seat: usize, cost: &ManaCost) -> bool {
        self.can_afford_spell(seat, cost, None)
    }

    /// Like [`Self::can_afford`], for casting the card `card_id`: mana that is restricted to
    /// spells like it counts (rule 106.6).
    pub(crate) fn can_afford_spell(
        &self,
        seat: usize,
        cost: &ManaCost,
        card_id: Option<&str>,
    ) -> bool {
        let spell = card_id.map(|id| Self::card_spell_state(seat, id));
        self.can_auto_pay(seat, cost, spell.as_ref())
            || self.payable_by_hand(seat, cost, spell.as_ref(), None)
    }

    /// Whether a payment plan exists and the player has the life that it costs.
    fn plan_affordable(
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

    /// Whether the player can pay `cost` without one object of `used`: an ability that taps or
    /// sacrifices its source as a cost can't use that source's mana to pay the rest.
    pub(crate) fn can_afford_without(&self, seat: usize, cost: &ManaCost, used: GroupId) -> bool {
        let mut sources = self.mana_sources(seat, &[], None);
        for source in &mut sources {
            if source.group == used {
                source.qty = &source.qty - &Qty::ONE;
            }
        }
        sources.retain(|s| s.qty.is_positive());
        let pool = self.spendable_pool(seat, None);
        self.plan_affordable(seat, &pool, &sources, cost)
            || self.payable_by_hand(seat, cost, None, Some(used))
    }

    /// Whether auto pay can pay `cost` by tapping sources only. It never sacrifices a permanent.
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

    /// The player's untapped mana sources whose costs and effects fit `usage`, for paying for
    /// `spell`, or for an ability when there is none. A source that `targeted` names is marked to
    /// be tapped last, because tapping it moves it to a new group and the target would be lost.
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
            for ab in &self.abilities_in_play(g) {
                let Ability::Activated {
                    costs,
                    effects,
                    is_mana_ability: true,
                    ..
                } = ab
                else {
                    continue;
                };
                // Auto pay leaves an ability that costs more than a tap, or that also does
                // something else, to the player.
                if costs.as_slice() != [Cost::Tap] || effects.len() != 1 {
                    continue;
                }
                let Some((_, mana, restriction)) = effects.iter().find_map(|e| e.added_mana())
                else {
                    continue;
                };
                let restriction = restriction
                    .map(|r| r.with_chosen(self.ability_chosen(g.id, &g.state).as_ref()));
                // Mana with a limit counts only for what the limit allows (rule 106.6).
                if let Some(r) = &restriction
                    && !self.restriction_allows(seat, r, spell)
                {
                    continue;
                }
                if let Some(mana) = self.source_mana(seat, g, mana) {
                    abilities.push((mana, restriction));
                }
            }
            if let Some((mana, limits)) = combine_mana_abilities(abilities) {
                sources.push(ManaSource {
                    group: g.id,
                    qty: g.qty.clone(),
                    mana,
                    limits,
                    keep_untapped: targeted.contains(&TargetChoice::Object(g.id)),
                    snow: self.is_snow_permanent(g),
                });
            }
        }
        sources
    }

    /// What one activation of a mana ability of `g` adds, or none when a payment plan cannot
    /// use it and the player has to activate it by hand.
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
            // What it makes depends on other permanents: the player taps it by hand.
            ManaProduction::CouldProduce { .. } => return None,
            // One mana of a color the player circled for this card (rule 207.5).
            ManaProduction::Circled => (1, self.circled_colors(g.id), ChoiceMode::Same),
            ManaProduction::Flexible {
                amount,
                options,
                mode,
            } => (amount_of(amount)?, options.clone(), *mode),
            ManaProduction::CommanderColorIdentity { amount, mode } => {
                (amount_of(amount)?, self.commander_mana_options(seat), *mode)
            }
        };
        // All the mana must be one color: the plan could mix colors, so leave such a source to
        // the player.
        if options.is_empty() || (mode == ChoiceMode::Same && amount > 1 && options.len() > 1) {
            return None;
        }
        Some(SourceMana::Choice { amount, options })
    }

    /// Adds to the pool the mana that permanents about to be sacrificed for a cost make, when
    /// the rest of the player's sources can't pay `cost` alone: a land can be tapped for mana
    /// and then sacrificed for the same ability (rules 605.3a, 118.3).
    fn float_mana_of_sacrificed(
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

    /// Taps the player's mana sources to pay `cost`, then pays it from the pool.
    pub(crate) fn auto_pay_mana(
        &mut self,
        seat: usize,
        cost: &ManaCost,
        targeted: &[TargetChoice],
    ) -> Result<(), DecisionError> {
        self.auto_pay_mana_for(seat, cost, targeted, None)
            .map(|_| ())
    }

    /// How much mana left the pool of the seat since it held `before`.
    pub(crate) fn pool_spent_since(&self, seat: usize, before: &Qty) -> u64 {
        (before - &self.players[seat].mana_pool.total())
            .to_i64()
            .unwrap_or(0)
            .max(0) as u64
    }

    /// Like [`Self::auto_pay_mana`], paying for `spell`, which restricted mana may be spent on.
    /// Returns how much mana was spent.
    pub(crate) fn auto_pay_mana_for(
        &mut self,
        seat: usize,
        cost: &ManaCost,
        targeted: &[TargetChoice],
        spell: Option<&ObjectState>,
    ) -> Result<u64, DecisionError> {
        let sources = self.mana_sources(seat, targeted, spell);
        let cost = &self.payable_cost(seat, cost);
        let plan = plan_payment(&self.spendable_pool(seat, spell), &sources, cost)
            .ok_or_else(|| DecisionError::InvalidDecision("Could not pay mana cost".to_string()))?;
        for tap in plan.taps {
            let snow = self.group_is_snow(tap.group);
            let new_split_id = self.gen_group_id();
            let (mut split, place) = self
                .battlefield
                .split_off_in_place(tap.group, &Qty::ONE, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(tap.group.0))?;
            split.state.tapped = true;
            // A land the spell targets keeps its group, pinned, so the target stays legal.
            // Every other land joins the pile of its tapped copies.
            let targeted_land = targeted.contains(&TargetChoice::Object(tap.group));
            let keep_id = split.id;
            let tapped_id =
                self.battlefield
                    .insert_at(place, split.state, Qty::ONE, targeted_land, keep_id);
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
        // Triggered mana abilities of the taps add their mana before the cost is paid (rule 605.4a).
        self.resolve_mana_triggers();
        let before = self.players[seat].mana_pool.total();
        let Some(life) = self.pay_pool_for(seat, cost, spell) else {
            return Err(DecisionError::InvalidDecision(
                "Could not pay mana cost".to_string(),
            ));
        };
        let spent = self.pool_spent_since(seat, &before);
        self.pay_life(seat, &Qty::from(i64::from(life)));
        Ok(spent)
    }

    /// The name of the adventure half of a card, when the adventure was cast (rule 715.3).
    /// What the log calls a spell when that is not the name of the whole card: the adventure half
    /// that was cast, or nothing that tells what a face-down spell is (rule 708.4).
    pub(crate) fn logged_spell_name(
        &self,
        card_id: &str,
        as_adventure: bool,
        face_down: bool,
    ) -> Option<String> {
        if face_down {
            return Some(FACE_DOWN_NAME.to_string());
        }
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
        let is_command = self.command.find(spell_group_id).is_some();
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
        } else if is_command {
            let sg = self
                .command
                .split_off(spell_group_id, &Qty::ONE, new_split_id)
                .ok_or(DecisionError::ObjectNotFound(spell_group_id.0))?;
            (sg, ZoneId::Command)
        } else if self.players[seat].hand.find(spell_group_id).is_none() {
            // The top card of the library, cast because of an effect (rule 401.5).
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

        // The designation goes away as the copy becomes cast (rules 723.3c and 601.2i).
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
        // The card turns face up as it is cast, and the exile links no longer apply (rules
        // 406.3a and 400.7).
        stack_state.face_down = false;
        // The caster controls the spell, whoever owns the card (rule 601.2a).
        stack_state.controller = PlayerId(seat);
        stack_state.exiled_with = None;
        stack_state.may_cast_by = None;
        if let Some(ref pending) = self.pending_cast {
            stack_state.chosen_modes = pending.chosen_modes.clone();
            stack_state.x_value = pending.x_value.clone();
            stack_state.division = pending.division.clone();
            // Only a card cast for its flashback cost is exiled afterwards (rule 702.34a).
            stack_state.cast_with_flashback = pending.is_flashback
                && self.catalog.get(&card_id).is_some_and(|def| {
                    def.face
                        .alternative_costs
                        .iter()
                        .any(|c| matches!(c, Cost::Flashback(_)))
                });
            stack_state.kicker_paid = pending.kicker_paid;
            self.set_cast_form(&mut stack_state, pending, &card_id);
            stack_state.on_an_adventure = false;
            stack_state.face_down_viewer = None;
            stack_state.mutating = pending.mutate;
            if pending.face_down {
                stack_state.face_down_ward = self.catalog.get(&card_id).is_some_and(|d| {
                    d.faces.first().is_some_and(|f| {
                        f.alternative_costs
                            .iter()
                            .any(|c| matches!(c, mtg_ir::cost::Cost::Disguise(_)))
                    })
                });
            }
        }

        let stack_cast_as_adventure = stack_state.cast_as_adventure;
        let cast_face_down = stack_state.face_down;
        if cast_from_face_down_exile {
            self.create_delayed_triggers_for_face_down_cast(seat);
        }
        let exile_cost = self
            .pending_cast
            .as_ref()
            .and_then(|p| p.exile_cost.clone())
            .unwrap_or_default();
        let new_gid = self.gen_group_id();
        self.stack
            .push_top(Group::new(new_gid, Qty::ONE, stack_state));
        self.pay_exile_cost(seat, new_gid, &exile_cost);
        self.apply_spell_cast_static_grants(new_gid);
        self.grant_keywords_to_cast_spell(new_gid, &card_id, seat);
        if matches!(from_zone, ZoneId::Graveyard(_)) {
            self.grant_abilities_to_graveyard_cast(new_gid, &card_id, seat);
        }
        self.trigger_ward(new_gid);
        self.stack_just_resolved = false;

        self.give_priority_after_action(seat);
        let face_name = self.logged_spell_name(&card_id, stack_cast_as_adventure, cast_face_down);
        self.log_events.push(LogEvent::CastSpell {
            seat,
            card_id: card_id.clone(),
            face_name,
        });
        self.players[seat].spells_cast_this_turn += 1;
        // A cost change that waited for the next spell is used up (rule 611.2f).
        let used: Vec<_> = self
            .next_spell_effects
            .iter()
            .filter(|(s, _)| *s == seat)
            .map(|(_, id)| *id)
            .collect();
        if !used.is_empty() {
            self.next_spell_effects.retain(|(s, _)| *s != seat);
            self.continuous_effects.retain(|e| !used.contains(&e.id));
        }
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

    /// Static abilities such as "creature spells you cast have haste" give the spell the ability
    /// as it is cast (rule 610.5).
    fn grant_keywords_to_cast_spell(&mut self, spell: GroupId, card_id: &str, seat: usize) {
        let Some(def) = self.catalog.get(card_id) else {
            return;
        };
        let face = &def.face;
        let mut gained: Vec<(GroupId, mtg_ir::KeywordId)> = Vec::new();
        for g in &self.battlefield.groups {
            let ctrl = self.effective_controller(g);
            if ctrl != seat {
                continue;
            }
            for ab in &self.abilities_in_play(g) {
                let Ability::Static(sa) = ab else {
                    continue;
                };
                for m in &sa.modifications {
                    if let ContinuousModification::SpellsCastGainKeyword(k) = m
                        && sa.filter.matches_static(
                            &face.card_types,
                            &face.supertypes,
                            &face.subtypes,
                            &face.colors(),
                            false,
                            true,
                        )
                    {
                        gained.push((g.id, *k));
                    }
                }
            }
        }
        for (source, keyword) in gained {
            let id = self.gen_effect_id();
            let timestamp = self.gen_timestamp();
            self.continuous_effects.push(crate::ContinuousEffectRecord {
                id,
                timestamp,
                source,
                controller: seat,
                duration: mtg_ir::EffectDuration::Indefinite,
                modification: ContinuousModification::AddKeyword(keyword),
                filter: None,
                condition: None,
            });
            if let Some(group) = self.stack.find_mut(spell) {
                group.state.applied_effects.push(id);
            }
        }
    }

    /// A spell cast from the graveyard under an effect gains the abilities that effect gives,
    /// which stay with the permanent until the game ends (rule 611.3d).
    fn grant_abilities_to_graveyard_cast(&mut self, spell: GroupId, card_id: &str, seat: usize) {
        let Some(def) = self.catalog.get(card_id) else {
            return;
        };
        let Some(found) = self.graveyard_cast_gains(seat, card_id, &def.face) else {
            return;
        };
        for (source, gains) in found {
            for ability in gains {
                let id = self.gen_effect_id();
                let timestamp = self.gen_timestamp();
                self.continuous_effects.push(crate::ContinuousEffectRecord {
                    id,
                    timestamp,
                    source,
                    controller: seat,
                    duration: mtg_ir::EffectDuration::Indefinite,
                    modification: ContinuousModification::AddAbility(Box::new(ability)),
                    filter: None,
                    condition: None,
                });
                if let Some(group) = self.stack.find_mut(spell) {
                    group.state.applied_effects.push(id);
                }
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
    ) -> Result<(), DecisionError> {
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
        } = ability.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not an activated ability".to_string(),
            ));
        };

        // The cost with the effects that make activated abilities cost more or less (rule 602.1e).
        let costs = self.activation_costs(group, &costs, is_mana_ability);

        // Split off qty for this activation. The part that acts comes back to the same place.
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

        let mut mana_cost = ManaCost::default();
        let mut sacrificed = false;
        let mut sacrifices_granter = false;
        let mut sacrifices: Vec<(GroupId, Qty)> = Vec::new();
        let mut crew_power: Option<u32> = None;
        let mut tapped_for_cost = false;
        let mut station = false;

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
                    tapped_for_cost = true;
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
                        split_group
                            .state
                            .counters
                            .insert(CounterKind::Loyalty, &current + &Qty::Small(*delta));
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
                Cost::Crew(power) => {
                    crew_power = Some(*power);
                }
                Cost::Station => {
                    crew_power = Some(1);
                    station = true;
                }
                Cost::Untap => {
                    split_group.state.tapped = false;
                }
                Cost::PayPlayerCounters { kind, count } => {
                    self.pay_player_counters_cost(seat, *kind, count)?;
                }
                Cost::Kicker(_)
                | Cost::Flashback(_)
                | Cost::Morph(_)
                | Cost::Mutate(_)
                | Cost::Megamorph(_)
                | Cost::Disguise(_)
                | Cost::ManaCostOf(_)
                | Cost::MayExileFromGraveyard { .. }
                | Cost::ExileSelfFromGraveyard => {}
                Cost::DiscardCard(count) => {
                    self.pay_discard_cost(seat, count)?;
                }
            }
        }

        let keep_id = split_group.id;
        let actual =
            self.battlefield
                .insert_at(place, split_group.state, qty.clone(), false, keep_id);
        // Tapping a permanent for a cost makes it become tapped (rule 603.2e).
        if tapped_for_cost {
            self.game_events.push(crate::events::GameEvent {
                kind: crate::events::GameEventKind::BecomesTapped { object: actual },
                qty: qty.clone(),
            });
        }
        let mut station_power: Option<i64> = None;
        if let Some(power) = crew_power {
            let tapped_power = self.pay_crew(seat, actual, power)?;
            if station {
                station_power = Some(tapped_power);
            }
        }
        self.float_mana_of_sacrificed(seat, &mana_cost, &sacrifices);
        // A permanent can grant an ability to itself, and then it is the source as it is now.
        let granter =
            granter_id.map(|id| self.granter_of_source(if id == group_id { actual } else { id }));
        let mut granter = match granter {
            Some(g) if g.group == actual => {
                Some(g).filter(|_| crate::granter::names_granter(&effects))
            }
            other => self.bind_granter(other, &(&costs, &effects)),
        };
        let mark = self.granter_move_mark(granter);
        for (gid, q) in sacrifices {
            self.sacrifice_permanent(gid, &q);
        }
        if sacrifices_granter && let Some(g) = granter {
            self.sacrifice_permanent(g.group, &Qty::ONE);
        }
        // The ability's source is the group the permanent is in now, or was in when it was
        // sacrificed, not the pile it was split from.
        let source_group_id = actual;
        source_snapshot.old_group_id = actual;
        if sacrificed {
            self.sacrifice_permanent(actual, &qty);
        }
        self.follow_granter(&mut granter, mark);

        let pending_activation = PendingActivation {
            source_group_id,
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
            x_value: station_power
                .map(Qty::from)
                .or_else(|| self.pending_cast.as_ref().and_then(|p| p.x_value.clone())),
            granter,
            copy_link,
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

    /// The permanents the player may sacrifice for a cost: those they control that match the
    /// filter, where "another" leaves out `source`.
    pub(crate) fn sacrifice_options(
        &self,
        seat: usize,
        source: GroupId,
        filter: &Filter,
    ) -> Vec<(GroupId, Qty)> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| {
                self.effective_controller(g) == seat
                    && self.matches_static_ability_filter(g, filter, source, seat)
            })
            .map(|g| (g.id, g.qty.clone()))
            .collect()
    }

    /// Whether the player can pay a sacrifice cost for an ability of `source`.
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

    /// Asks the player what to sacrifice for the cost of an activation, unless it was chosen or
    /// only one choice exists. Returns whether a question is now pending, in which case the
    /// activation is submitted again once it is answered.
    pub(crate) fn begin_activation_sacrifice(
        &mut self,
        seat: usize,
        source: GroupId,
        costs: &[Cost],
        activation: crate::decision::Decision,
        asker: crate::ability_text::Asker,
    ) -> Result<bool, DecisionError> {
        if self.activation_sacrifice.is_some() {
            return Ok(false);
        }
        let Some((filter, count)) = costs.iter().find_map(|c| match c {
            Cost::Sacrifice { filter, count } => Some((filter, count)),
            _ => None,
        }) else {
            return Ok(false);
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
            return Ok(false);
        }
        let prior = self
            .pending_request
            .clone()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        self.pending_activation = Some((activation, prior));
        self.pending_request = Some(DecisionRequest::ChooseSacrifice {
            seat,
            filter: filter.clone(),
            count: count_qty,
            options,
            cancellable: true,
            source_name: asker.source_name,
            text: asker.text,
        });
        Ok(true)
    }

    /// The permanents chosen to sacrifice for an activation's cost. Without a choice, such as
    /// when the activation was not asked, the first permanents that fit are taken.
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

    /// The untapped creatures the player may tap to crew, as piles with the power of each
    /// creature (rule 702.122a). A creature that is summoning sick can crew.
    pub(crate) fn crew_options(&self, seat: usize, vehicle: GroupId) -> Vec<(GroupId, Qty, i32)> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| g.id != vehicle && !g.state.tapped)
            .filter_map(|g| {
                let chars = self.compute_characteristics(g);
                if chars.controller != seat || !chars.card_types.contains(&CardType::Creature) {
                    return None;
                }
                let power = chars.power.filter(|p| *p > 0)?;
                Some((g.id, g.qty.clone(), power))
            })
            .collect()
    }

    /// Asks which creatures to tap to crew, unless they were chosen. Returns whether a question
    /// is now pending, in which case the activation is submitted again once it is answered.
    pub(crate) fn begin_activation_crew(
        &mut self,
        seat: usize,
        vehicle: GroupId,
        costs: &[Cost],
        activation: crate::decision::Decision,
    ) -> Result<bool, DecisionError> {
        if self.activation_crew.is_some() {
            return Ok(false);
        }
        let Some(power) = costs.iter().find_map(|c| match c {
            Cost::Crew(p) => Some(*p),
            // Station taps one creature that has power (rule 702.184a).
            Cost::Station => Some(1),
            _ => None,
        }) else {
            return Ok(false);
        };
        let options = self.crew_options(seat, vehicle);
        let available = options.iter().fold(0i64, |acc, (_, q, p)| {
            acc.saturating_add(q.to_i64().unwrap_or(i64::MAX).saturating_mul(*p as i64))
        });
        if available < power as i64 {
            return Err(DecisionError::InvalidDecision(
                "Not enough power to crew".to_string(),
            ));
        }
        let prior = self
            .pending_request
            .clone()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        self.pending_activation = Some((activation, prior));
        self.pending_request = Some(DecisionRequest::ChooseCrew {
            seat,
            vehicle,
            power,
            options,
            cancellable: true,
        });
        Ok(true)
    }

    /// The number of cards a discard cost asks for.
    pub(crate) fn discard_cost_count(count: &Value) -> usize {
        match count {
            Value::Fixed(q) => q.to_i64().unwrap_or(1).max(0) as usize,
            _ => 1,
        }
    }

    /// The cards in a hand, one entry for each card of a pile.
    pub(crate) fn hand_cards(&self, seat: usize) -> Vec<GroupId> {
        let mut cards = Vec::new();
        for g in &self.players[seat].hand.groups {
            let copies = g.qty.to_i64().unwrap_or(1).max(0) as usize;
            cards.extend(std::iter::repeat_n(g.id, copies));
        }
        cards
    }

    /// Whether the player has enough cards in hand to pay a discard cost.
    pub(crate) fn can_pay_discard(&self, seat: usize, count: &Value) -> bool {
        self.hand_cards(seat).len() >= Self::discard_cost_count(count)
    }

    /// Asks which cards to discard for the cost of an activation, unless they were chosen or
    /// the whole hand is discarded. Returns whether a question is now pending, in which case the
    /// activation is submitted again once it is answered.
    pub(crate) fn begin_activation_discard(
        &mut self,
        seat: usize,
        costs: &[Cost],
        activation: crate::decision::Decision,
    ) -> Result<bool, DecisionError> {
        if self.activation_discard.is_some() {
            return Ok(false);
        }
        let Some(count) = costs.iter().find_map(|c| match c {
            Cost::DiscardCard(n) => Some(Self::discard_cost_count(n)),
            _ => None,
        }) else {
            return Ok(false);
        };
        if count == 0 {
            return Ok(false);
        }
        let cards = self.hand_cards(seat);
        if cards.len() < count {
            return Err(DecisionError::InvalidDecision(
                "Not enough cards to discard".to_string(),
            ));
        }
        if cards.len() == count {
            self.activation_discard = Some(cards);
            return Ok(false);
        }
        let prior = self
            .pending_request
            .clone()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        self.pending_activation = Some((activation, prior));
        let mut distinct = cards;
        distinct.dedup();
        self.pending_request = Some(DecisionRequest::DiscardToHandSize {
            seat,
            count,
            cards: distinct,
        });
        Ok(true)
    }

    /// Discards the cards chosen for a discard cost (rule 701.9).
    fn pay_discard_cost(&mut self, seat: usize, count: &Value) -> Result<(), DecisionError> {
        let chosen = match self.activation_discard.take() {
            Some(chosen) => chosen,
            None => {
                // Nothing was asked: discard the first cards of the hand.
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
        self.discard_hand_cards(seat, &chosen)
    }

    /// Taps the creatures chosen to crew a Vehicle (rule 702.122a) and returns their total
    /// power, which a station cost uses for its counters (rule 702.184a).
    fn pay_crew(
        &mut self,
        seat: usize,
        vehicle: GroupId,
        power: u32,
    ) -> Result<i64, DecisionError> {
        let options = self.crew_options(seat, vehicle);
        let chosen = match self.activation_crew.take() {
            Some(chosen) => chosen,
            None => {
                // Nothing was asked: tap the first creatures with enough power.
                let mut needed = power as i64;
                let mut picked = Vec::new();
                for (gid, qty, each) in self.crew_options(seat, vehicle) {
                    if needed <= 0 {
                        break;
                    }
                    let each = each as i64;
                    let take = qty
                        .to_i64()
                        .unwrap_or(i64::MAX)
                        .min((needed + each - 1) / each);
                    picked.push((gid, Qty::Small(take)));
                    needed -= take * each;
                }
                if needed > 0 {
                    return Err(DecisionError::InvalidDecision(
                        "Not enough power to crew".to_string(),
                    ));
                }
                picked
            }
        };
        let mut total_power = 0i64;
        for (gid, qty) in chosen {
            if let Some((_, _, each)) = options.iter().find(|(o, _, _)| *o == gid) {
                total_power = total_power
                    .saturating_add(qty.to_i64().unwrap_or(1).saturating_mul(i64::from(*each)));
            }
            let new_gid = self.modify_battlefield_state(gid, &qty, |s| s.tapped = true);
            self.game_events.push(crate::events::GameEvent {
                kind: crate::events::GameEventKind::BecomesTapped {
                    object: new_gid.unwrap_or(gid),
                },
                qty,
            });
        }
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::Crew { vehicle },
            qty: Qty::ONE,
        });
        Ok(total_power)
    }

    /// Sacrifices `qty` of a permanent: it moves to its owner's graveyard, so "dies" triggers
    /// see it, and sacrifice triggers fire (rule 701.17).
    pub(crate) fn sacrifice_permanent(&mut self, gid: GroupId, qty: &Qty) {
        let Some(group) = self.battlefield.find(gid) else {
            return;
        };
        let state = group.state.clone();
        let owner = state.owner.0;
        self.record_battlefield_lki(gid, state);
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::Sacrificed { object: gid },
            qty: qty.clone(),
        });
        self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
            object: gid,
            from: ZoneId::Battlefield,
            to: ZoneId::Graveyard(owner),
            qty: qty.clone(),
        });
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
            granter: activation.granter,
            copy_link: activation.copy_link,
        };

        let mut stack_state = ObjectState::new_ability(ab_on_stack, PlayerId(seat));
        self.note_crime_if_committed(seat, &targets);
        stack_state.targets = targets;
        stack_state.chosen_modes = activation.chosen_modes;
        stack_state.x_value = activation.x_value;

        let ability_name = self.object_name(&stack_state);
        self.log_events.push(crate::game::LogEvent::Note(format!(
            "Seat {} activates {ability_name}",
            seat + 1
        )));
        let new_gid = self.gen_group_id();
        self.stack
            .push_top(Group::new(new_gid, activation.qty.clone(), stack_state));
        self.hold_acted_on(new_gid);
        self.trigger_ward(new_gid);
        self.stack_just_resolved = false;
        self.give_priority_after_action(seat);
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

    pub(crate) fn apply_cancel_cast(&mut self) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        if !req.cancellable() {
            return Err(DecisionError::InvalidDecision(
                "Cannot cancel a mandatory choice".to_string(),
            ));
        }
        // Backing out of a question about an activation's cost: nothing was paid.
        if let Some((_, prior_request)) = self.pending_activation.take() {
            self.pending_request = Some(prior_request);
            self.activation_sacrifice = None;
            self.activation_crew = None;
            self.activation_discard = None;
            self.decision_log.push(Decision::CancelCast);
            return Ok(());
        }
        if self.pending_cast.is_none() {
            return Err(DecisionError::InvalidDecision(
                "No spell is being cast".to_string(),
            ));
        }
        self.restore_cast_checkpoint()?;
        self.decision_log.push(Decision::CancelCast);
        Ok(())
    }

    /// Takes back everything since the spell, ability or action that is being paid for began.
    pub(crate) fn restore_cast_checkpoint(&mut self) -> Result<(), DecisionError> {
        let checkpoint = self.cast_checkpoint.take().ok_or_else(|| {
            DecisionError::InvalidDecision("This cast cannot be undone".to_string())
        })?;
        let log = std::mem::take(&mut self.decision_log);
        *self = *checkpoint;
        self.decision_log = log;
        self.pending_activation = None;
        self.activation_sacrifice = None;
        self.activation_crew = None;
        self.activation_discard = None;
        Ok(())
    }

    pub(crate) fn apply_cast_spell(
        &mut self,
        group_id: crate::object::GroupId,
    ) -> Result<(), DecisionError> {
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
        let is_flashback = self.players[seat].graveyard.find(group_id).is_some();
        let card_id = if is_flashback {
            self.players[seat]
                .graveyard
                .find(group_id)
                .and_then(|g| match &g.state.kind {
                    ObjectKind::Card(id) => Some(id.clone()),
                    _ => None,
                })
        } else {
            // A card on an adventure is cast from exile (rule 715.3d).
            self.players[seat]
                .hand
                .find(group_id)
                .or_else(|| {
                    self.exile.find(group_id).filter(|g| {
                        g.state.may_cast_by == Some(seat)
                            || (g.state.owner == PlayerId(seat)
                                && (g.state.on_an_adventure
                                    || g.state.prepare_copy
                                    || g.state.face_down_viewer == Some(PlayerId(seat))))
                    })
                })
                // A commander is cast from the command zone (rule 903.8).
                .or_else(|| {
                    self.command
                        .find(group_id)
                        .filter(|g| g.state.commander.is_some() && g.state.owner == PlayerId(seat))
                })
                // The top card of the library, when an effect lets the seat cast it (rule 401.5).
                .or_else(|| {
                    self.players[seat]
                        .library
                        .runs
                        .first()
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
            .get(&card_id)
            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

        // The cast can be cancelled until the spell is on the stack: keep the game as
        // it is now, without its own log, which stays with the game.
        let mut checkpoint = self.clone();
        checkpoint.cast_checkpoint = None;
        checkpoint.decision_log = Vec::new();
        self.cast_checkpoint = Some(Box::new(checkpoint));

        self.pending_cast = Some(PendingCast {
            is_flashback,
            ..PendingCast::new(seat, group_id)
        });
        self.advance_cast(seat)?;
        self.decision_log.push(Decision::CastSpell { group_id });
        Ok(())
    }

    pub(crate) fn apply_choose_targets(
        &mut self,
        targets: Vec<crate::object::TargetChoice>,
    ) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let DecisionRequest::ChooseTargets {
            seat,
            spell_group_id,
            targets: specs,
            legal_choices,
            ..
        } = req
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing targets".to_string(),
            ));
        };
        let mut seat = *seat;
        let spell_group_id = *spell_group_id;

        // Slots of an "up to" target may stay empty, from the end of the list on (rule 115.6).
        let required = specs
            .iter()
            .rposition(|spec| !spec.up_to)
            .map_or(0, |last| last + 1);
        if targets.len() > specs.len() || targets.len() < required {
            return Err(DecisionError::InvalidDecision(
                "Wrong target count".to_string(),
            ));
        }
        for (idx, target) in targets.iter().enumerate() {
            if !legal_choices[idx].contains(target) {
                return Err(DecisionError::InvalidDecision(
                    "Illegal target choice".to_string(),
                ));
            }
        }
        // One use of the word "target" cannot take the same object or player twice,
        // though two uses can (rule 601.2c). A counted pile holds several equal
        // objects, so one use may name it once for each object in it.
        let groups = mtg_ir::target::TargetSpec::slot_groups(specs);
        for (index, target) in targets.iter().enumerate() {
            let times = (0..targets.len())
                .filter(|&other| groups[other] == groups[index] && targets[other] == *target)
                .count();
            let allowed = match target {
                TargetChoice::Player(_) => 1,
                TargetChoice::Object(gid) => self.objects_in_pile(*gid, times),
            };
            if times > allowed {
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
            // "Change a target" changes exactly one target, if any can change (rule 115.7b).
            if changed > 1 || (changeable && changed == 0) {
                return Err(DecisionError::InvalidDecision(
                    "Exactly one target must change".to_string(),
                ));
            }
        }
        self.decision_log.push(Decision::ChooseTargets {
            targets: targets.clone(),
        });
        // Some of the targets are an opponent's choice (rules 601.7 and 602.3).
        let targets = match self.advance_target_stage(&targets) {
            crate::target_choice::StageOutcome::NotStaged => targets,
            crate::target_choice::StageOutcome::Asked => return Ok(()),
            crate::target_choice::StageOutcome::Done(controller, all) => {
                seat = controller;
                all
            }
        };
        if let Some(copy) = self.pending_retarget.take() {
            self.pending_retarget_one = false;
            // New targets for a copy of a spell or ability (rule 707.10c).
            if let Some(run) = self.stack.runs.iter_mut().find(|r| r.id == copy) {
                run.state.targets = targets;
            }
            self.pending_request = None;
            self.priority_player = Some(self.active_player);
            self.consecutive_passes = 0;
            if self.pending_resolution.is_some() {
                self.continue_resolution();
                self.release_pins();
            }
            return Ok(());
        }
        if let Some(pt) = self.pending_trigger.take() {
            self.put_triggered_ability_on_stack_with_targets(pt, targets);
            if let Some(req) = self.process_pending_triggers_apnap() {
                self.pending_request = Some(req);
            }
            return Ok(());
        }
        if self
            .pending_cast
            .as_ref()
            .is_some_and(|pending| pending.activation.is_some())
        {
            return self.finish_pending_activation(seat, targets);
        }
        self.finish_cast(seat, spell_group_id, targets)?;
        Ok(())
    }

    pub(crate) fn apply_choose_modes(&mut self, modes: Vec<usize>) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let seat = req
            .seat()
            .ok_or_else(|| DecisionError::InvalidDecision("Request has no seat".to_string()))?;
        if !matches!(req, DecisionRequest::ChooseModes { .. }) {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseModes".to_string(),
            ));
        }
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
            return self.finish_modal_trigger(modes);
        }
        if !modes.is_empty() {
            self.note_dilemma(seat);
        }
        if let Some(ref mut pending) = self.pending_cast {
            pending.chosen_modes = modes.clone();
            pending.modes_chosen = true;
        }
        self.decision_log.push(Decision::ChooseModes { modes });
        self.advance_cast(seat)?;
        Ok(())
    }

    pub(crate) fn apply_choose_x(&mut self, x_value: crate::qty::Qty) -> Result<(), DecisionError> {
        // The amount of life a permanent pays as it enters (rule 607.2g).
        if self.pending_enter_copy.is_some() {
            return self.apply_enter_pay_amount(x_value);
        }
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let seat = req
            .seat()
            .ok_or_else(|| DecisionError::InvalidDecision("Request has no seat".to_string()))?;
        let DecisionRequest::ChooseX { min, max, .. } = req else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseX".to_string(),
            ));
        };
        if &x_value < min || max.as_ref().is_some_and(|m| &x_value > m) {
            return Err(DecisionError::InvalidDecision(
                "X value out of bounds".to_string(),
            ));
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
        self.advance_cast(seat)?;
        Ok(())
    }

    pub(crate) fn apply_choose_sacrifice(
        &mut self,
        choices: Vec<(crate::object::GroupId, crate::qty::Qty)>,
    ) -> Result<(), DecisionError> {
        let req = self
            .pending_request
            .as_ref()
            .ok_or_else(|| DecisionError::InvalidDecision("No pending request".to_string()))?;
        let seat = req
            .seat()
            .ok_or_else(|| DecisionError::InvalidDecision("Request has no seat".to_string()))?;
        let DecisionRequest::ChooseSacrifice { count, options, .. } = req else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseSacrifice".to_string(),
            ));
        };
        let mut total_qty = Qty::ZERO;
        for (gid, qty) in &choices {
            total_qty += qty;
            let avail = options
                .iter()
                .find(|(ogid, _)| ogid == gid)
                .map(|(_, q)| q)
                .ok_or_else(|| {
                    DecisionError::InvalidDecision(
                        "Chosen permanent not in sacrifice options".to_string(),
                    )
                })?;
            if qty > avail {
                return Err(DecisionError::InvalidDecision(
                    "Sacrificing more than available".to_string(),
                ));
            }
        }
        if &total_qty != count {
            return Err(DecisionError::InvalidDecision(
                "Sacrificed quantity does not match required count".to_string(),
            ));
        }

        // The sacrifice is the cost of an ability: pay it with the activation, which
        // goes on with the permanents chosen.
        if let Some((activation, prior_request)) = self.pending_activation.take() {
            self.activation_sacrifice = Some(choices.clone());
            self.pending_request = Some(prior_request);
            let result = self.submit(activation);
            if result.is_err() {
                self.activation_sacrifice = None;
                return result;
            }
            self.decision_log
                .push(Decision::ChooseSacrifice { choices });
            return Ok(());
        }

        for (gid, qty) in &choices {
            self.sacrifice_permanent(*gid, qty);
        }

        // An effect made the player sacrifice: the spell or ability that did it goes on.
        if self.pending_cast.is_none() && self.pending_resolution.is_some() {
            self.decision_log
                .push(Decision::ChooseSacrifice { choices });
            self.pending_request = None;
            self.continue_resolution();
            self.release_pins();
            return Ok(());
        }

        if let Some(ref mut pending) = self.pending_cast {
            pending.sacrifice_done = true;
        }
        self.decision_log
            .push(Decision::ChooseSacrifice { choices });
        self.advance_cast(seat)?;
        Ok(())
    }

    pub(crate) fn apply_choose_face(&mut self, choice_index: usize) -> Result<(), DecisionError> {
        if self.pending_read_ahead.is_some() {
            return self.apply_read_ahead_choice(choice_index);
        }
        if self.pending_mutate.is_some() {
            return self.apply_mutate_choice(choice_index);
        }
        if self
            .pending_sticker_keepers
            .first()
            .is_some_and(|k| k.asking)
        {
            return self.apply_sticker_keeper_choice(choice_index);
        }
        if self.pending_arrangements.first().is_some_and(|a| a.asking) {
            return self.apply_arrangement_choice(choice_index);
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
            self.release_pins();
            self.execute_play_land(seat, group_id, opt.face_index)?;
            self.decision_log
                .push(Decision::ChooseFace { choice_index });
            return Ok(());
        }
        if let Some(ref mut pending) = self.pending_cast {
            pending.face_index = Some(opt.face_index);
            pending.is_fused = opt.is_fused;
            pending.is_prototyped = opt.is_prototyped;
            pending.face_down = opt.is_face_down;
            pending.mutate = opt.is_mutate;
            pending.kicker_paid = opt.is_kicked;
            if opt.is_alternative {
                pending.alternative_cost = opt.mana_cost.clone();
            }
        }
        self.decision_log
            .push(Decision::ChooseFace { choice_index });
        self.advance_cast(seat)?;
        Ok(())
    }
}
