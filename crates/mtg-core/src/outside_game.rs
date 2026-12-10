//! Cards from outside the game (rule 108.3b).

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::object::{ObjectState, PlayerId};
use crate::qty::Qty;
use crate::queued_choices::QueuedChoice;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::Filter;
use mtg_ir::effect::Effect;
use serde::{Deserialize, Serialize};

/// A card of the sideboard that a player may take, as the table shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct OutsideCardOption {
    pub card_id: String,
    pub name: String,
    pub mana_cost: Option<mtg_ir::mana::ManaCost>,
}

impl Game {
    /// The sideboard cards of `seat` that fit the filter, one of each card.
    fn outside_card_options(&self, seat: usize, filter: &Filter) -> Vec<OutsideCardOption> {
        let mut options: Vec<OutsideCardOption> = Vec::new();
        for card_id in &self.players[seat].sideboard {
            if options.iter().any(|o| &o.card_id == card_id) {
                continue;
            }
            let state = ObjectState::new_card(card_id.clone(), PlayerId(seat));
            if !self.state_matches_filter(&state, filter, seat) {
                continue;
            }
            let Some(def) = self.catalog.get(card_id) else {
                continue;
            };
            options.push(OutsideCardOption {
                card_id: card_id.clone(),
                name: def.face.name.clone(),
                mana_cost: def.face.mana_cost.clone(),
            });
        }
        options
    }

    fn take_outside_card(&mut self, seat: usize, card_id: &str) {
        let Some(index) = self.players[seat]
            .sideboard
            .iter()
            .position(|c| c == card_id)
        else {
            return;
        };
        let card_id = self.players[seat].sideboard.remove(index);
        let state = ObjectState::new_card(card_id, PlayerId(seat));
        let gid = self.gen_group_id();
        self.players[seat].hand.insert(state, Qty::ONE, false, gid);
    }

    /// One player takes a card from outside the game: nothing when no card fits, the card
    /// itself when only one fits, and a question when several do.
    pub(crate) fn outside_card_choice(&mut self, seat: usize, filter: &Filter) {
        let options = self.outside_card_options(seat, filter);
        match options.len() {
            0 => {}
            1 => self.take_outside_card(seat, &options[0].card_id.clone()),
            _ => {
                self.pending_request = Some(DecisionRequest::ChooseOutsideGameCard {
                    seat,
                    cards: options,
                });
            }
        }
    }

    pub(crate) fn apply_choose_outside_game_card(
        &mut self,
        choice_index: usize,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseOutsideGameCard { seat, cards }) =
            self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting ChooseOutsideGameCard".to_string(),
            ));
        };
        let card = cards.get(choice_index).ok_or_else(|| {
            DecisionError::InvalidDecision("Card choice index out of bounds".to_string())
        })?;
        self.take_outside_card(seat, &card.card_id);
        self.pending_request = None;
        self.decision_log
            .push(Decision::ChooseOutsideGameCard { choice_index });
        if self.pending_cast.is_none() && self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }

    /// A player takes a card they own from outside the game into their hand. The card comes
    /// from the sideboard the player started the game with, so that player owns it.
    pub(crate) fn action_take_from_outside_game(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::TakeFromOutsideGame { filter, player } = eff else {
            return;
        };
        for seat in self.eval_context_player(player, controller, context) {
            context.queued_choices.push(QueuedChoice::OutsideCard {
                seat,
                filter: filter.clone(),
            });
        }
        self.run_queued_choices(context);
    }
}
