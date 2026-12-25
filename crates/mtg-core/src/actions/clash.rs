use crate::decision::{Decision, DecisionError, DecisionRequest, LibraryArrangeKind};
use crate::game::{Game, PendingResolution};
use crate::library_actions::PendingArrange;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::ObjProperty;

impl Game {
    pub(crate) fn action_clash(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Clash { with } = eff else {
            return;
        };
        self.last_clash_winner = None;
        let opponents = self.eval_context_player(with, controller, context);
        match opponents.as_slice() {
            [] => {}
            [only] => self.clash_between([controller, *only], context),
            _ => {
                let asker = self.stack_group_asker(context.source);
                context.pending = Some(PendingResolutionChoice::ClashOpponent);
                self.pending_request = Some(DecisionRequest::ChoosePlayer {
                    seat: controller,
                    options: opponents,
                    assists: false,
                    gift: None,
                    cancellable: false,
                    source_name: asker.source_name,
                    text: asker.text,
                });
            }
        }
    }

    pub(crate) fn apply_choose_player(&mut self, choice: usize) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChoosePlayer { seat, options, .. }) =
            self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "No player choice is pending".into(),
            ));
        };
        if !options.contains(&choice) {
            return Err(DecisionError::InvalidDecision(
                "That player cannot be chosen".into(),
            ));
        }
        let asks_a_player = |res: &PendingResolution| {
            matches!(
                res.context.pending,
                Some(
                    PendingResolutionChoice::ClashOpponent
                        | PendingResolutionChoice::DemonstrateOpponent
                )
            )
        };
        let asked = self.pending_resolution.as_ref().is_some_and(asks_a_player);
        if !asked && (self.choose_tribute_opponent(choice) || self.enchant_chosen_player(choice)) {
            return Ok(());
        }
        let Some(mut res) = self.pending_resolution.take_if(|res| asks_a_player(res)) else {
            return Err(DecisionError::InvalidDecision(
                "Unexpected pending player choice".into(),
            ));
        };
        let question = res.context.pending.take();
        self.pending_request = None;
        self.decision_log.push(Decision::ChoosePlayer { choice });
        if matches!(question, Some(PendingResolutionChoice::DemonstrateOpponent)) {
            self.demonstrate_to(choice, &mut res.context);
        } else {
            self.clash_between([seat, choice], &mut res.context);
        }
        self.pending_resolution = Some(res);
        if self.pending_request.is_none() {
            self.resume_resolution_after_choice();
        }
        Ok(())
    }

    fn clash_between(&mut self, seats: [usize; 2], context: &mut ResolutionContext) {
        let mut revealed: Vec<(usize, i64)> = Vec::new();
        let mut arranges = Vec::new();
        for seat in self.apnap_order(seats.to_vec()) {
            let cards = self.split_top_library_cards(seat, 1);
            let Some((_, state)) = cards.first() else {
                continue;
            };
            self.reveal_object_state(seat, state);
            let mana_value = self.get_object_property(state, ObjProperty::ManaValue);
            revealed.push((seat, mana_value));
            arranges.push(PendingArrange {
                seat,
                library_owner: seat,
                kind: LibraryArrangeKind::Clash,
                cards,
                answer: None,
            });
        }
        let highest = revealed.iter().map(|(_, value)| *value).max();
        let mut winners = revealed.iter().filter(|(_, value)| Some(*value) == highest);
        self.last_clash_winner = match (winners.next(), winners.next()) {
            (Some((seat, _)), None) => Some(*seat),
            _ => None,
        };
        self.start_arrange_batch(arranges, context);
    }
}
