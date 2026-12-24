use crate::decision::DecisionRequest;
use crate::game::Game;
use crate::object::{ObjectState, PlayerId};
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use mtg_ir::Filter;
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_learn(
        &mut self,
        _eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        if !self.players[controller].hand.groups.is_empty() {
            let asker = self.stack_group_asker(context.source);
            context.pending = Some(PendingResolutionChoice::LearnAskDiscard { controller });
            self.pending_request = Some(DecisionRequest::ChooseOptional {
                seat: controller,
                ability: context.source,
                source_name: asker.source_name,
                text: "Discard a card to draw a card?".to_string(),
                skips_step: false,
            });
            return;
        }
        self.learn_offer_lesson(controller, context);
    }

    pub(crate) fn learn_offer_lesson(
        &mut self,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let filter = Filter::HasSubtype("Lesson".to_string());
        let has_lesson = self.players[controller].sideboard.iter().any(|cid| {
            let state = ObjectState::new_card(cid.clone(), PlayerId(controller));
            self.state_matches_filter(&state, &filter, Some(context.source), controller)
        });
        if !has_lesson {
            return;
        }
        let asker = self.stack_group_asker(context.source);
        context.pending = Some(PendingResolutionChoice::LearnAskLesson { controller });
        self.pending_request = Some(DecisionRequest::ChooseOptional {
            seat: controller,
            ability: context.source,
            source_name: asker.source_name,
            text: "Reveal a Lesson card you own from outside the game and put it into your hand?"
                .to_string(),
            skips_step: false,
        });
    }

    pub(crate) fn answer_learn_ask_discard(&mut self, controller: usize, accept: bool) {
        let Some(mut res) = self.pending_resolution.take() else {
            return;
        };
        if !accept {
            self.learn_offer_lesson(controller, &mut res.context);
            self.pending_resolution = Some(res);
            return;
        }
        let cards: Vec<_> = self.players[controller]
            .hand
            .groups
            .iter()
            .map(|g| g.id)
            .collect();
        match cards.len() {
            0 => {
                self.learn_offer_lesson(controller, &mut res.context);
            }
            1 => {
                self.discard_by_effect(controller, &[(cards[0], crate::qty::Qty::ONE)]);
                if self.pending_request.is_some() {
                    res.context.pending =
                        Some(PendingResolutionChoice::LearnWaitDiscard { controller });
                } else {
                    self.draw_cards(controller, 1);
                }
            }
            _ => {
                res.context.pending =
                    Some(PendingResolutionChoice::LearnWaitDiscard { controller });
                self.pending_request = Some(DecisionRequest::DiscardToHandSize {
                    seat: controller,
                    count: 1,
                    cards,
                });
            }
        }
        self.pending_resolution = Some(res);
    }

    pub(crate) fn finish_learn_discard(&mut self) {
        let Some(res) = self.pending_resolution.as_mut() else {
            return;
        };
        if let Some(PendingResolutionChoice::LearnWaitDiscard { controller }) = res.context.pending
        {
            res.context.pending = None;
            self.draw_cards(controller, 1);
        }
    }

    pub(crate) fn answer_learn_ask_lesson(&mut self, controller: usize, accept: bool) {
        if !accept {
            return;
        }
        let source = self
            .pending_resolution
            .as_ref()
            .map(|r| r.context.source)
            .unwrap_or(crate::object::GroupId(0));
        let filter = Filter::HasSubtype("Lesson".to_string());
        self.outside_card_choice(controller, &filter, source);
    }
}
