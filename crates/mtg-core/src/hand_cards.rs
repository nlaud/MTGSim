use crate::decision::{Decision, DecisionError, DecisionRequest, HandCardsPurpose};
use crate::game::{DecisionOutcome, Game, LogEvent};
use crate::object::{GroupId, ObjectKind};

fn wrong(why: &str) -> DecisionError {
    DecisionError::InvalidDecision(why.to_string())
}

impl Game {
    pub(crate) fn copies_in_hand(&self, seat: usize, card: GroupId) -> usize {
        self.players[seat]
            .hand
            .find(card)
            .and_then(|g| g.qty.to_usize())
            .unwrap_or(0)
    }

    pub fn default_hand_cards(&self, most: bool) -> Vec<GroupId> {
        let Some(DecisionRequest::ChooseHandCards {
            seat,
            object,
            options,
            min,
            max,
            purpose,
            ..
        }) = &self.pending_request
        else {
            return Vec::new();
        };
        if most && *purpose == HandCardsPurpose::Splice {
            return self.cards_to_splice();
        }
        let wanted = if most {
            max.map_or(usize::MAX, |max| max as usize)
        } else {
            *min as usize
        };
        options
            .iter()
            .flat_map(|id| {
                let copies = self
                    .copies_in_hand(*seat, *id)
                    .saturating_sub(usize::from(id == object));
                std::iter::repeat_n(*id, copies)
            })
            .take(wanted)
            .collect()
    }

    pub(crate) fn reveal_hand_cards(&mut self, seat: usize, cards: &[GroupId]) {
        for card in cards {
            if let Some(ObjectKind::Card(card_id)) =
                self.players[seat].hand.find(*card).map(|g| &g.state.kind)
            {
                let card_id = card_id.clone();
                self.log_events.push(LogEvent::Reveal { seat, card_id });
            }
        }
    }

    pub(crate) fn check_hand_cards(&self, choices: &[GroupId]) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseHandCards {
            seat,
            object,
            options,
            min,
            max,
            ..
        }) = &self.pending_request
        else {
            return Err(wrong("No choice of cards in hand is pending"));
        };
        if choices.len() < *min as usize || max.is_some_and(|max| choices.len() > max as usize) {
            return Err(wrong("Choose a different number of cards"));
        }
        let more_than_held = |id: &GroupId| {
            let copies = self
                .copies_in_hand(*seat, *id)
                .saturating_sub(usize::from(id == object));
            choices.iter().filter(|c| *c == id).count() > copies
        };
        if choices
            .iter()
            .any(|id| !options.contains(id) || more_than_held(id))
        {
            return Err(wrong("That card cannot be chosen"));
        }
        Ok(())
    }

    pub(crate) fn apply_choose_hand_cards(
        &mut self,
        choices: Vec<GroupId>,
    ) -> Result<DecisionOutcome, DecisionError> {
        let Some(DecisionRequest::ChooseHandCards {
            seat,
            object,
            purpose,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(wrong("No choice of cards in hand is pending"));
        };
        self.check_hand_cards(&choices)?;
        let outcome = match purpose {
            HandCardsPurpose::Amplify => {
                self.finish_amplify(seat, &choices)?;
                DecisionOutcome::Handled
            }
            HandCardsPurpose::Discard | HandCardsPurpose::Reveal | HandCardsPurpose::Exile => {
                return Err(wrong("No cost is waiting for a choice"));
            }
            HandCardsPurpose::DiscardToLibrary => {
                self.place_discards(&choices)?;
                DecisionOutcome::Handled
            }
            HandCardsPurpose::Splice => self.finish_splice(seat, &choices)?,
            HandCardsPurpose::AuraSwap => {
                self.pending_request = None;
                self.finish_aura_swap(seat, object, &choices);
                self.continue_resolution();
                self.release_pins();
                DecisionOutcome::Handled
            }
        };
        self.decision_log
            .push(Decision::ChooseHandCards { choices });
        Ok(outcome)
    }
}
