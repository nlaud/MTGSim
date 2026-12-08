//! Copying spells and abilities (rule 707.10) and casting copies of cards (rules 707.12 to
//! 707.14).

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{Game, PendingCast};
use crate::object::{Group, GroupId, ObjectKind, ObjectState, PlayerId, TargetChoice};
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::ObjRef;

impl Game {
    /// The spell or ability on the stack an effect copies: the one that set the ability off
    /// ("that spell"), or the chosen target.
    fn copied_stack_object(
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

    /// Puts a copy of the spell or ability on the stack, under the control of `controller`,
    /// with the given targets when there are some. Returns the copy.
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
        self.stack
            .push_top(Group::new(new_gid, run.qty.clone(), state));
        self.bump_characteristics_generation();
        Some(new_gid)
    }

    /// Whether the object is a legal target for every target of the spell or ability on the
    /// stack (rules 707.10d and 707.10e).
    fn legal_for_every_target(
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
            // Equal objects sit in one pile that is one choice, and each of them is its own
            // object to copy for.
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

    /// The state a card had where it last existed: where it is now, or the snapshot taken when
    /// it left (rules 707.14 and 608.2h).
    fn last_known_card_state(&self, gid: GroupId) -> Option<ObjectState> {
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

    /// Creates a copy of the card in exile, outside every player's reach until it is cast
    /// (rule 707.12). Returns its group.
    fn create_card_copy(&mut self, card_id: &str, controller: usize) -> GroupId {
        let mut state = ObjectState::new_card(card_id.to_string(), PlayerId(controller));
        state.is_copy = true;
        let gid = self.gen_group_id();
        self.exile.insert(state, Qty::ONE, true, gid);
        gid
    }

    /// The source notes the name of a card, so a later copy can be made of that card wherever
    /// it has gone (rule 707.14). The card is noted as it is in the graveyard now.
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
                    // The card an earlier step moved: what it was where it last was.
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
                // The copy is made from the Oracle reference of the name, outside the game.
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
                if let ObjRef::Result(i) = object
                    && let Some(items) = context.steps.get(*i).map(|r| &r.objects)
                {
                    for item in items {
                        if let Some((crate::zone::ZoneId::Exile, landed)) =
                            self.lki.moved_to(item.group_id)
                            // Only a double-faced card can be cast transformed (rule 712.6b).
                            && self.exile.find(landed).is_some_and(|g| {
                                !*transformed
                                    || self.get_card_def(&g.state.kind).is_some_and(|def| {
                                        def.layout == mtg_ir::CardLayout::Transform
                                    })
                            })
                        {
                            context.cast_copy_queue.push(landed);
                        }
                    }
                }
                context.cast_copy_free = *without_paying;
                context.cast_copy_transformed = *transformed;
                self.ask_next_cast_copy(context, controller);
                return;
            }
            _ => return,
        };
        for card_id in copies {
            let gid = self.create_card_copy(&card_id, controller);
            context.cast_copy_queue.push(gid);
        }
        context.cast_copy_free = without_paying;
        context.cast_copy_transformed = matches!(
            eff,
            Effect::CastCopy {
                transformed: true,
                ..
            } | Effect::CastExiled {
                transformed: true,
                ..
            }
        );
        self.ask_next_cast_copy(context, controller);
    }

    /// Asks the controller about the next copy in the queue. Copies not cast cease to exist.
    pub(crate) fn ask_next_cast_copy(
        &mut self,
        context: &mut ResolutionContext,
        controller: usize,
    ) {
        context.cast_copy_asked = None;
        while !context.cast_copy_queue.is_empty() {
            let gid = context.cast_copy_queue.remove(0);
            let Some(group) = self.exile.find(gid) else {
                continue;
            };
            let name = self
                .get_card_def(&group.state.kind)
                .map(|d| {
                    if context.cast_copy_transformed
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
            context.cast_copy_asked = Some(gid);
            self.pending_request = Some(DecisionRequest::ChooseOptional {
                skips_step: false,
                seat: controller,
                ability: gid,
                source_name: name,
                text,
            });
            return;
        }
    }

    fn drop_card_copy(&mut self, gid: GroupId) {
        if self.exile.find(gid).is_some_and(|g| g.state.is_copy) {
            self.exile.groups.retain(|g| g.id != gid);
        }
    }

    /// The answer to "cast a copy of this card?". Returns None when no copy is being asked
    /// about, so the caller carries on with its own optional effect.
    pub(crate) fn answer_cast_copy(&mut self, accept: bool) -> Option<Result<(), DecisionError>> {
        let asked = self
            .pending_resolution
            .as_ref()
            .and_then(|r| r.context.cast_copy_asked)?;
        self.pending_request = None;
        self.decision_log.push(Decision::ChooseOptional { accept });
        let mut res = self.pending_resolution.take()?;
        res.context.cast_copy_asked = None;
        let controller = res.controller;
        if !accept {
            self.drop_card_copy(asked);
            self.ask_next_cast_copy(&mut res.context, controller);
            let asking = self.pending_request.is_some();
            self.pending_resolution = Some(res);
            if !asking {
                self.continue_resolution();
                self.release_pins();
            }
            return Some(Ok(()));
        }
        res.context.cast_copy_in_progress = Some(res.context.cast_copy_free);
        // A double-faced card cast transformed is put on the stack with its back face up
        // (rule 712.8a). A card that is not double-faced is cast as usual.
        let transformed_face = (res.context.cast_copy_transformed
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
        if let Err(_e) = self.advance_cast(controller) {
            // The copy has no legal way to be cast: it ceases to exist.
            self.pending_cast = None;
            self.drop_card_copy(asked);
            self.after_copy_cast(controller);
        }
        Some(Ok(()))
    }

    /// Whether the cast in progress is the cast of a copy during a resolution, and whether it
    /// costs nothing.
    pub(crate) fn copy_cast_is_free(&self) -> bool {
        self.pending_resolution
            .as_ref()
            .and_then(|r| r.context.cast_copy_in_progress)
            .unwrap_or(false)
    }

    /// The cast of a copy is over: asks about the next copy, or goes on resolving.
    pub(crate) fn after_copy_cast(&mut self, controller: usize) {
        let Some(mut res) = self.pending_resolution.take() else {
            return;
        };
        if res.context.cast_copy_in_progress.take().is_none() {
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
