use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{DecisionOutcome, Game};
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::Effect;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingVillainous {
    pub seats: Vec<usize>,
    pub option_a: String,
    pub option_b: String,
    pub effects_a: Vec<Effect>,
    pub effects_b: Vec<Effect>,
}

impl Game {
    pub(crate) fn action_villainous_choice(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::VillainousChoice {
            player,
            option_a,
            option_b,
            effects_a,
            effects_b,
        } = eff
        else {
            return;
        };
        let raw_seats = self.eval_context_player(player, controller, context);
        let mut seats = Vec::new();
        for seat in self.apnap_order(raw_seats) {
            let extra = self.extra_villainous_choices(seat);
            for _ in 0..=extra {
                seats.push(seat);
            }
        }
        let state = PendingVillainous {
            seats,
            option_a: option_a.clone(),
            option_b: option_b.clone(),
            effects_a: effects_a.clone(),
            effects_b: effects_b.clone(),
        };
        self.ask_next_villainous(state, context);
    }

    fn extra_villainous_choices(&self, seat: usize) -> u32 {
        let mut extra = 0u32;
        for opponent in (0..self.players.len()).filter(|other| *other != seat) {
            for (modification, copies) in self.static_modifications_of(opponent) {
                if let ContinuousModification::ExtraVillainousChoice(n) = modification {
                    let copies = u32::try_from(copies).unwrap_or(u32::MAX);
                    extra = extra.saturating_add(n.saturating_mul(copies));
                }
            }
        }
        extra
    }

    pub(crate) fn ask_next_villainous(
        &mut self,
        state: PendingVillainous,
        context: &mut ResolutionContext,
    ) {
        let Some(&seat) = state.seats.first() else {
            return;
        };
        let asker = self.stack_group_asker(context.source);
        let options = [&state.option_a, &state.option_b]
            .iter()
            .map(|option| option.replace('~', &asker.source_name))
            .collect();
        context.pending = Some(PendingResolutionChoice::Villainous(state));
        self.pending_request = Some(DecisionRequest::ChooseEffectOption {
            seat,
            title: "Face a villainous choice".to_string(),
            options,
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    pub(crate) fn finish_villainous_choice(
        &mut self,
        choice: usize,
        mut state: PendingVillainous,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        if state.seats.is_empty() {
            return;
        }
        let seat = state.seats.remove(0);
        let tc = context.trigger_context.get_or_insert_with(Default::default);
        tc.triggering_player = Some(seat);
        let effects = if choice == 0 {
            state.effects_a.clone()
        } else {
            state.effects_b.clone()
        };
        let later = std::mem::take(&mut context.queued_choices);
        self.run_effects(&effects, controller, context);
        if !state.seats.is_empty() {
            context
                .queued_choices
                .push(crate::queued_choices::QueuedChoice::VillainousNext(state));
        }
        context.queued_choices.extend(later);
    }

    pub(crate) fn apply_choose_effect_option(
        &mut self,
        choice: usize,
    ) -> Result<DecisionOutcome, DecisionError> {
        let Some(DecisionRequest::ChooseEffectOption { options, .. }) =
            self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "No effect option choice is pending".into(),
            ));
        };
        if choice >= options.len() {
            return Err(DecisionError::InvalidDecision(
                "Effect option index out of range".into(),
            ));
        }
        if self.pending_enter_copy.is_some() {
            return self.finish_enter_option(choice);
        }
        let Some(mut res) = self.pending_resolution.take() else {
            return Err(DecisionError::InvalidDecision(
                "No pending resolution for option choice".into(),
            ));
        };
        let pending = res.context.pending.take();
        self.pending_request = None;
        self.decision_log
            .push(Decision::ChooseEffectOption { choice });
        let mut free_cast = None;
        match pending {
            Some(PendingResolutionChoice::Villainous(state)) => {
                self.finish_villainous_choice(choice, state, res.controller, &mut res.context);
            }
            Some(PendingResolutionChoice::Endure {
                object,
                seat,
                count,
            }) => {
                self.finish_endure(choice, object, seat, count);
            }
            Some(PendingResolutionChoice::Fabricate { object, count }) => {
                self.finish_fabricate(choice, object, count, res.controller, &mut res.context);
            }
            Some(PendingResolutionChoice::Cascade(state)) => {
                self.answer_cascade_land(choice, state, &mut res.context);
            }
            Some(PendingResolutionChoice::Discover(discovery)) => {
                let seat = discovery.seat;
                free_cast = self
                    .answer_discover(choice, discovery, &mut res.context)
                    .map(|card| (seat, card));
            }
            other => {
                res.context.pending = other;
                self.pending_resolution = Some(res);
                return Err(DecisionError::InvalidDecision(
                    "Unexpected pending option choice".into(),
                ));
            }
        }
        self.pending_resolution = Some(res);
        if let Some((seat, card)) = free_cast {
            self.start_resolution_cast(seat, card);
            return Ok(DecisionOutcome::Handled);
        }
        if self.pending_request.is_some() {
            return Ok(DecisionOutcome::Handled);
        }
        self.continue_resolution();
        self.release_pins();
        Ok(DecisionOutcome::Handled)
    }
}
