use crate::decision::{Decision, DecisionRequest};
use crate::game::{Game, PendingCast};
use crate::object::{Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::resolution::{CastCopyState, PendingResolutionChoice, ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::ObjRef;

const MOST_COPIES_AIMED: usize = 32;

fn aim_all(targets: &[TargetChoice], at: TargetChoice) -> Vec<TargetChoice> {
    targets
        .iter()
        .map(|target| if target.is_chosen() { at } else { *target })
        .collect()
}

impl Game {
    pub(crate) fn copied_stack_object(
        &self,
        spell: &Affected,
        context: &ResolutionContext,
    ) -> Option<GroupId> {
        match spell {
            Affected::Ref(ObjRef::Triggering) => context
                .trigger_context
                .as_ref()
                .and_then(|tc| tc.triggering_object.as_ref())
                .map(|snap| snap.old_group_id),
            _ => context.current_targets.first().and_then(|t| match t {
                TargetChoice::Object(gid) => Some(*gid),
                _ => None,
            }),
        }
    }

    pub(crate) fn push_copy_of_stack_object(
        &mut self,
        original: GroupId,
        controller: usize,
        targets: Option<Vec<TargetChoice>>,
    ) -> Option<GroupId> {
        let mut state = self.stack.find(original)?.state.clone();
        if let Some(targets) = targets {
            state.targets = targets;
        }
        Some(self.push_copies_of_state(&state, controller, Qty::ONE))
    }

    pub(crate) fn legal_for_every_target(
        &self,
        original: GroupId,
        controller: usize,
        choice: &TargetChoice,
    ) -> bool {
        let Some(run) = self.stack.find(original) else {
            return false;
        };
        let slots = self.stack_object_target_slots(&run.state);
        if slots.is_empty() {
            return false;
        }
        slots.iter().all(|spec| {
            self.get_legal_target_choices(
                controller,
                &spec.filter,
                Some(Self::targeting_source(run)),
            )
            .contains(choice)
        })
    }

    pub(crate) fn action_copy_for_each_could_target(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::CopyForEachCouldTarget { spell, candidates } = eff else {
            return;
        };
        let Some(original) = self.copied_stack_object(spell, context) else {
            return;
        };
        let Some(run) = self.stack.find(original) else {
            return;
        };
        let current = run.state.targets.clone();
        let choices: Vec<TargetChoice> = self
            .get_legal_target_choices(controller, candidates, Some(Self::targeting_source(run)))
            .into_iter()
            .filter(|c| !current.contains(c))
            .filter(|c| self.legal_for_every_target(original, controller, c))
            .collect();
        for choice in choices {
            let objects = match &choice {
                TargetChoice::Object(gid) => self.objects_in_pile(*gid, 1000).max(1),
                TargetChoice::Player(_) | TargetChoice::Skipped => 1,
            };
            for _ in 0..objects {
                let own_target = self.aimed_at_one_member(choice);
                self.push_copy_of_stack_object(
                    original,
                    controller,
                    Some(aim_all(&current, own_target)),
                );
            }
        }
    }

    fn aimed_at_one_member(&mut self, choice: TargetChoice) -> TargetChoice {
        match choice {
            TargetChoice::Object(pile) => TargetChoice::Object(
                self.split_and_pin_one(ZoneId::Battlefield, pile)
                    .unwrap_or(pile),
            ),
            TargetChoice::Player(_) | TargetChoice::Skipped => choice,
        }
    }

    pub(crate) fn action_copy_spell_times(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::CopySpellTimes {
            target,
            count,
            choose_new_targets,
        } = eff
        else {
            return;
        };
        let Some(state) = self.copied_spell_state(target, context) else {
            return;
        };
        let times = self.eval_amount(count, context);
        if !times.is_positive() || self.stack_object_cant_be_copied(&state) {
            return;
        }
        if state.targets.is_empty() || !choose_new_targets {
            self.push_copies_of_state(&state, controller, times);
            return;
        }
        let apart = times
            .to_usize()
            .unwrap_or(usize::MAX)
            .min(MOST_COPIES_AIMED);
        let rest = &times - &Qty::from(apart as u64);
        if rest.is_positive() {
            self.push_copies_of_state(&state, controller, rest);
        }
        for _ in 0..apart {
            let copy = self.push_copy_apart(&state, controller);
            self.queued_retargets.push((copy, controller));
        }
        self.offer_next_new_targets();
    }

    pub(crate) fn copied_spell_state(
        &self,
        target: &Affected,
        context: &ResolutionContext,
    ) -> Option<ObjectState> {
        let spell = match target {
            Affected::Ref(ObjRef::Source) => context.source_permanent(),
            _ => self.copied_stack_object(target, context)?,
        };
        let kept = context
            .trigger_context
            .as_ref()
            .and_then(|trigger| trigger.triggering_object.as_ref())
            .filter(|kept| kept.old_group_id == spell && kept.state.without_epic);
        if let Some(kept) = kept {
            return Some(kept.state.clone());
        }
        self.stack
            .find(spell)
            .map(|run| run.state.clone())
            .or_else(|| {
                self.lki
                    .get(spell)
                    .filter(|last| last.zone == crate::zone::ZoneId::Stack)
                    .map(|last| last.state.clone())
            })
    }

    fn push_copies_of_state(
        &mut self,
        spell: &ObjectState,
        controller: usize,
        times: Qty,
    ) -> GroupId {
        let copies = self.copies_of_state(spell, controller, times);
        let copy = self.stack.push_top(copies);
        self.bump_characteristics_generation();
        self.emit_becomes_target(copy, &[]);
        copy
    }

    fn push_copy_apart(&mut self, spell: &ObjectState, controller: usize) -> GroupId {
        let copy = self.copies_of_state(spell, controller, Qty::ONE);
        let id = copy.id;
        self.stack.push_top_unmerged(copy);
        self.bump_characteristics_generation();
        self.emit_becomes_target(id, &[]);
        id
    }

    fn copies_of_state(&mut self, spell: &ObjectState, controller: usize, times: Qty) -> Group {
        let mut state = spell.clone();
        state.controller = PlayerId(controller);
        state.owner = PlayerId(controller);
        state.is_copy = true;
        state.commander = None;
        state.cast_from_hand = false;
        state.mana_spent = 0;
        state.colors_spent.clear();
        state.convoke_mark = None;
        state.phyrexian_paid_with_life = 0;
        Group::new(self.gen_group_id(), times, state)
    }

    pub(crate) fn offer_next_new_targets(&mut self) {
        while self.pending_retarget.is_none() && !self.queued_retargets.is_empty() {
            let (copy, controller) = self.queued_retargets.remove(0);
            self.offer_new_targets(copy, controller);
        }
    }

    pub(crate) fn action_copy_with_target(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::CopyWithTarget { spell, .. } = eff else {
            return;
        };
        let Some(original) = self.copied_stack_object(spell, context) else {
            return;
        };
        let Some(choice) = context.current_targets.first().cloned() else {
            return;
        };
        let Some(run) = self.stack.find(original) else {
            return;
        };
        let current = run.state.targets.clone();
        if !self.legal_for_every_target(original, controller, &choice) {
            return;
        }
        self.push_copy_of_stack_object(original, controller, Some(aim_all(&current, choice)));
    }

    pub(crate) fn last_known_card_state(&self, gid: GroupId) -> Option<ObjectState> {
        let mut found = None;
        for p in &self.players {
            if let Some(g) = p.graveyard.find(gid).or_else(|| p.hand.find(gid)) {
                found = Some(g.state.clone());
            }
        }
        found
            .or_else(|| self.exile.find(gid).map(|g| g.state.clone()))
            .or_else(|| self.lki.get(gid).map(|s| s.state.clone()))
    }

    fn create_card_copy(&mut self, card_id: &str, controller: usize) -> GroupId {
        let mut state = ObjectState::new_card(card_id.to_string(), PlayerId(controller));
        state.is_copy = true;
        let gid = self.gen_group_id();
        self.exile
            .insert(state, Qty::ONE, crate::PilePin::Pinned, gid);
        gid
    }

    pub(crate) fn action_note_card_name(&mut self, context: &mut ResolutionContext) {
        let noted = context
            .current_targets
            .iter()
            .find_map(|t| match t {
                TargetChoice::Object(gid) => self.last_known_card_state(*gid),
                _ => None,
            })
            .and_then(|state| match state.kind {
                ObjectKind::Card(card_id) => Some(card_id),
                _ => None,
            });
        let source = context.source_permanent();
        if let Some(card_id) = noted
            && self.battlefield.find(source).is_some()
        {
            self.modify_battlefield_state(source, &Qty::ONE, |s| s.noted_card = Some(card_id));
        }
    }

    pub(crate) fn action_cast_copy(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let (without_paying, copies) = match eff {
            Effect::CastCopy {
                cards,
                without_paying,
                ..
            } => {
                let mut copies = Vec::new();
                let mut states: Vec<ObjectState> = Vec::new();
                match cards {
                    Affected::Ref(ObjRef::Result(i)) => {
                        if let Some(o) = context.steps.get(*i).and_then(|r| r.objects.first()) {
                            states.push(o.snapshot.state.clone());
                        }
                    }
                    Affected::Ref(ObjRef::Triggering) => states.extend(
                        context
                            .trigger_context
                            .as_ref()
                            .and_then(|trigger| trigger.triggering_object.as_ref())
                            .map(|object| object.state.clone()),
                    ),
                    Affected::Ref(ObjRef::Granter) => {
                        states.extend(
                            context
                                .granter
                                .and_then(|granter| self.last_known_card_state(granter.group)),
                        );
                    }
                    other => {
                        let named: Vec<TargetChoice> = match other {
                            Affected::Ref(ObjRef::Target(i)) => {
                                context.target_at(*i).cloned().into_iter().collect()
                            }
                            _ => context.current_targets.clone(),
                        };
                        for t in named {
                            if let TargetChoice::Object(gid) = t
                                && let Some(state) = self.last_known_card_state(gid)
                            {
                                states.push(state);
                            }
                        }
                    }
                }
                for state in states {
                    if let ObjectKind::Card(card_id) = &state.kind {
                        copies.push(card_id.clone());
                    }
                }
                (*without_paying, copies)
            }
            Effect::CastCopyByName {
                name,
                without_paying,
            } => {
                let found = self.catalog.get_by_name(name).map(|d| d.card_id);
                (*without_paying, found.into_iter().collect())
            }
            Effect::CastNotedCopy { without_paying } => {
                let noted = self
                    .battlefield
                    .find(context.source_permanent())
                    .map(|g| g.state.noted_card.clone())
                    .or_else(|| {
                        let snapshot = context.source_snapshot.as_ref()?;
                        Some(snapshot.state.noted_card.clone())
                    })
                    .flatten();
                (*without_paying, noted.into_iter().collect())
            }
            Effect::CastExiled {
                object,
                transformed,
                without_paying,
            } => {
                let mut queue = Vec::new();
                if let ObjRef::Result(i) = object
                    && let Some(items) = context.steps.get(*i).map(|r| &r.objects)
                {
                    for item in items {
                        if let Some((crate::zone::ZoneId::Exile, landed)) =
                            self.lki.moved_to(item.group_id)
                            && self.exile.find(landed).is_some_and(|g| {
                                !*transformed
                                    || self.get_card_def(&g.state.kind).is_some_and(|def| {
                                        def.layout == mtg_ir::CardLayout::Transform
                                    })
                            })
                        {
                            queue.push(landed);
                        }
                    }
                }
                context.pending = Some(PendingResolutionChoice::CastCopy(CastCopyState {
                    queue,
                    free: *without_paying,
                    transformed: *transformed,
                    ..CastCopyState::default()
                }));
                self.ask_next_cast_copy(context, controller);
                return;
            }
            _ => return,
        };
        let mut queue = Vec::new();
        for card_id in copies {
            let gid = self.create_card_copy(&card_id, controller);
            queue.push(gid);
        }
        context.pending = Some(PendingResolutionChoice::CastCopy(CastCopyState {
            queue,
            free: without_paying,
            transformed: matches!(
                eff,
                Effect::CastCopy {
                    transformed: true,
                    ..
                } | Effect::CastExiled {
                    transformed: true,
                    ..
                }
            ),
            only_playable: matches!(
                eff,
                Effect::CastCopy {
                    cards: Affected::Ref(ObjRef::Granter | ObjRef::Triggering),
                    ..
                }
            ),
            ..CastCopyState::default()
        }));
        self.ask_next_cast_copy(context, controller);
    }

    pub(crate) fn ask_next_cast_copy(
        &mut self,
        context: &mut ResolutionContext,
        controller: usize,
    ) {
        let Some(PendingResolutionChoice::CastCopy(state)) = context.pending.as_mut() else {
            return;
        };
        state.asked = None;
        let transformed = state.transformed;
        while !state.queue.is_empty() {
            let gid = state.queue.remove(0);
            let is_land = self.is_land_card(controller, gid);
            if state.only_playable
                && !(is_land && self.may_play_a_land_now(controller)
                    || self.can_cast_free(controller, gid, state.max_mana_value))
            {
                self.drop_card_copy(gid);
                continue;
            }
            let Some(group) = self.find_pending_spell_group(controller, gid, false) else {
                continue;
            };
            let name = self
                .get_card_def(&group.state.kind)
                .map(|d| {
                    if transformed
                        && d.layout == mtg_ir::CardLayout::Transform
                        && let Some(back) = d.faces.get(1)
                    {
                        back.name.clone()
                    } else {
                        d.name
                    }
                })
                .unwrap_or_default();
            let text = if group.state.is_copy {
                format!("Cast a copy of {name}?")
            } else if let Some(cast) = &state.keyword_cast {
                format!(
                    "Cast {name} for its {} cost?",
                    cast.keyword.name().to_lowercase()
                )
            } else if is_land {
                format!("Play {name}?")
            } else {
                format!("Cast {name}?")
            };
            state.asked = Some(gid);
            self.pending_request = Some(DecisionRequest::ChooseOptional {
                skips_step: false,
                seat: controller,
                ability: gid,
                source_name: name,
                text,
            });
            return;
        }
        context.pending = None;
    }

    fn drop_card_copy(&mut self, gid: GroupId) {
        if self.exile.find(gid).is_some_and(|g| g.state.is_copy) {
            self.exile.groups.retain(|g| g.id != gid);
        }
    }

    pub(crate) fn cast_copy_asked(&self) -> Option<GroupId> {
        self.pending_resolution.as_ref().and_then(|r| {
            let Some(PendingResolutionChoice::CastCopy(state)) = &r.context.pending else {
                return None;
            };
            state.asked
        })
    }

    pub(crate) fn answer_cast_copy(&mut self, asked: GroupId, accept: bool) {
        let Some(mut res) = self.pending_resolution.take() else {
            return;
        };
        self.pending_request = None;
        self.decision_log.push(Decision::ChooseOptional { accept });
        let mut controller = res.controller;
        if let Some(PendingResolutionChoice::CastCopy(state)) = res.context.pending.as_mut() {
            state.asked = None;
            controller = state.must_cast_as.unwrap_or(controller);
            if accept && state.only_one {
                state.queue.clear();
            }
        }
        if !accept {
            self.drop_card_copy(asked);
            self.ask_next_cast_copy(&mut res.context, controller);
            let asking = self.pending_request.is_some();
            self.pending_resolution = Some(res);
            if !asking {
                self.continue_resolution();
                self.release_pins();
            }
            return;
        }
        if self.is_land_card(controller, asked) {
            self.cast_checkpoint = None;
            let _ = self.execute_play_land(controller, asked, 0);
            self.ask_next_cast_copy(&mut res.context, controller);
            let asking = self.pending_request.is_some();
            self.pending_resolution = Some(res);
            if !asking {
                self.continue_resolution();
                self.release_pins();
            }
            return;
        }
        self.pending_resolution = Some(res);
        self.start_resolution_cast(controller, asked);
    }

    pub(crate) fn is_land_card(&self, seat: usize, card: GroupId) -> bool {
        self.find_pending_spell_group(seat, card, false)
            .and_then(|group| self.get_card_def(&group.state.kind))
            .is_some_and(|def| def.face.is_land())
    }

    fn may_play_a_land_now(&self, seat: usize) -> bool {
        seat == self.active_player && self.lands_played_this_turn < self.land_plays_allowed(seat)
    }

    pub(crate) fn start_resolution_cast(&mut self, seat: usize, card: GroupId) {
        let Some(PendingResolutionChoice::CastCopy(state)) = self
            .pending_resolution
            .as_mut()
            .and_then(|r| r.context.pending.as_mut())
        else {
            return;
        };
        state.in_progress = true;
        let (free, max_mana_value) = (state.free, state.max_mana_value);
        let keyword_cast = state.keyword_cast.clone();
        let back_face = state.transformed
            && self.exile.find(card).is_some_and(|g| {
                self.get_card_def(&g.state.kind)
                    .is_some_and(|d| d.layout == mtg_ir::CardLayout::Transform)
            });
        self.pending_cast = Some(PendingCast {
            face_index: back_face.then_some(1),
            free,
            max_mana_value,
            keyword_cast,
            ..PendingCast::new(seat, card)
        });
        match self.advance_cast(seat) {
            Ok(outcome) => self.store_decision_outcome(outcome),
            Err(_) => {
                self.pending_cast = None;
                self.cast_checkpoint = None;
                self.drop_card_copy(card);
                self.after_copy_cast(seat);
            }
        }
    }

    pub(crate) fn can_cast_free(
        &mut self,
        seat: usize,
        card: GroupId,
        max_mana_value: Option<u32>,
    ) -> bool {
        let before = self.pending_cast.replace(PendingCast {
            free: true,
            max_mana_value,
            ..PendingCast::new(seat, card)
        });
        let castable = self.has_legal_cast_face(seat, card) && !self.cast_prohibited_with_x(0);
        self.pending_cast = before;
        castable
    }

    pub(crate) fn casts_during_resolution(&self) -> bool {
        self.pending_resolution.as_ref().is_some_and(|res| {
            matches!(
                &res.context.pending,
                Some(PendingResolutionChoice::CastCopy(state)) if state.in_progress
            )
        })
    }

    pub(crate) fn after_copy_cast(&mut self, controller: usize) {
        let Some(mut res) = self.pending_resolution.take() else {
            return;
        };
        let took_in_progress = matches!(
            &mut res.context.pending,
            Some(PendingResolutionChoice::CastCopy(state)) if state.in_progress
        );
        if let Some(PendingResolutionChoice::CastCopy(state)) = res.context.pending.as_mut() {
            state.in_progress = false;
        }
        if !took_in_progress {
            self.pending_resolution = Some(res);
            return;
        }
        self.pending_request = None;
        self.ask_next_cast_copy(&mut res.context, controller);
        let asking = self.pending_request.is_some();
        self.pending_resolution = Some(res);
        if !asking {
            self.continue_resolution();
            self.release_pins();
        }
    }
}
