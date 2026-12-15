use crate::decision::{Decision, DecisionRequest};
use crate::game::{Game, PendingCast};
use crate::object::{Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::resolution::{CastCopyState, PendingResolutionChoice, ResolutionContext, StepResult};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::ObjRef;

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

    fn push_copy_of_stack_object(
        &mut self,
        original: GroupId,
        controller: usize,
        targets: Option<Vec<TargetChoice>>,
    ) -> Option<GroupId> {
        let run = self.stack.find(original).cloned()?;
        let new_gid = self.gen_group_id();
        let mut state = run.state.clone();
        state.controller = PlayerId(controller);
        state.is_copy = true;
        state.commander = None;
        if let Some(targets) = targets {
            state.targets = targets;
        }
        let copy = self.stack.push_top(Group::new(new_gid, Qty::ONE, state));
        self.bump_characteristics_generation();
        self.emit_becomes_target(copy, &[]);
        Some(copy)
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
            self.get_legal_target_choices(controller, &spec.filter)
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
        let slot_count = run.state.targets.len();
        let current = run.state.targets.clone();
        let choices: Vec<TargetChoice> = self
            .get_legal_target_choices(controller, candidates)
            .into_iter()
            .filter(|c| !current.contains(c))
            .filter(|c| self.legal_for_every_target(original, controller, c))
            .collect();
        for choice in choices {
            let objects = match &choice {
                TargetChoice::Object(gid) => self.objects_in_pile(*gid, 1000).max(1),
                TargetChoice::Player(_) => 1,
            };
            for _ in 0..objects {
                self.push_copy_of_stack_object(
                    original,
                    controller,
                    Some(vec![choice; slot_count]),
                );
            }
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
        let slot_count = run.state.targets.len();
        if !self.legal_for_every_target(original, controller, &choice) {
            return;
        }
        self.push_copy_of_stack_object(original, controller, Some(vec![choice; slot_count]));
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
                    asked: None,
                    in_progress: None,
                    free: *without_paying,
                    transformed: *transformed,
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
            asked: None,
            in_progress: None,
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
            let Some(group) = self.exile.find(gid) else {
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
                format!("Cast a copy of {name}")
            } else {
                format!("Cast {name}")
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
        let controller = res.controller;
        if let Some(PendingResolutionChoice::CastCopy(state)) = res.context.pending.as_mut() {
            state.asked = None;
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
        let transformed =
            if let Some(PendingResolutionChoice::CastCopy(state)) = res.context.pending.as_mut() {
                state.in_progress = Some(state.free);
                state.transformed
            } else {
                false
            };
        let transformed_face = (transformed
            && self.exile.find(asked).is_some_and(|g| {
                self.get_card_def(&g.state.kind)
                    .is_some_and(|d| d.layout == mtg_ir::CardLayout::Transform)
            }))
        .then_some(1);
        self.pending_resolution = Some(res);
        self.pending_cast = Some(PendingCast {
            face_index: transformed_face,
            ..PendingCast::new(controller, asked)
        });
        self.cast_checkpoint = None;
        match self.advance_cast(controller) {
            Ok(outcome) => self.store_decision_outcome(outcome),
            Err(_e) => {
                self.pending_cast = None;
                self.drop_card_copy(asked);
                self.after_copy_cast(controller);
            }
        }
    }

    pub(crate) fn copy_cast_is_free(&self) -> bool {
        self.pending_resolution
            .as_ref()
            .and_then(|r| match &r.context.pending {
                Some(PendingResolutionChoice::CastCopy(state)) => state.in_progress,
                _ => None,
            })
            .unwrap_or(false)
    }

    pub(crate) fn after_copy_cast(&mut self, controller: usize) {
        let Some(mut res) = self.pending_resolution.take() else {
            return;
        };
        let took_in_progress = matches!(
            &mut res.context.pending,
            Some(PendingResolutionChoice::CastCopy(state)) if state.in_progress.is_some()
        );
        if let Some(PendingResolutionChoice::CastCopy(state)) = res.context.pending.as_mut() {
            state.in_progress = None;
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
