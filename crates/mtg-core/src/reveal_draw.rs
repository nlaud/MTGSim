use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::object::GroupId;
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::continuous::{ContinuousModification, PlayerScope};
use mtg_ir::cost::Cost;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingReveal {
    pub seat: usize,
    pub group: GroupId,
    pub miracle: Vec<Cost>,
}

impl Game {
    pub(crate) fn may_reveal_first_draw(&self, seat: usize) -> bool {
        self.player_limited(seat, |m| match m {
            ContinuousModification::RevealFirstDraw => Some(PlayerScope::You),
            _ => None,
        })
    }

    pub(crate) fn note_first_draw(&mut self, seat: usize, group: GroupId) {
        let miracle = self.miracle_cost(seat, group);
        if !miracle.is_empty() || self.may_reveal_first_draw(seat) {
            self.pending_reveals.push(PendingReveal {
                seat,
                group,
                miracle,
            });
        }
    }

    pub(crate) fn offer_pending_reveal(&mut self) {
        if self.pending_cast.is_some()
            || self.pending_request.is_some()
            || self.pending_reveals.is_empty()
        {
            return;
        }
        while !self.pending_reveals.is_empty() {
            let next = self.pending_reveals.remove(0);
            if self.players[next.seat].hand.find(next.group).is_some() {
                self.pending_request = Some(DecisionRequest::RevealDrawnCard {
                    seat: next.seat,
                    group: next.group,
                    miracle: next.miracle,
                });
                return;
            }
        }
    }

    pub(crate) fn apply_reveal_drawn_card(&mut self, reveal: bool) -> Result<(), DecisionError> {
        let Some(DecisionRequest::RevealDrawnCard {
            seat,
            group,
            miracle,
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting RevealDrawnCard".to_string(),
            ));
        };
        self.pending_request = None;
        self.decision_log.push(Decision::RevealDrawnCard { reveal });
        if reveal {
            let group = self.reveal_hand_card(seat, group);
            if !miracle.is_empty() {
                self.trigger_miracle(seat, group, miracle);
            }
        }
        self.offer_pending_reveal();
        if self.pending_request.is_none() {
            self.resume_resolution_after_choice();
        }
        Ok(())
    }

    pub(crate) fn reveal_hand_card(&mut self, seat: usize, group: GroupId) -> GroupId {
        let group = self
            .split_and_pin_one(ZoneId::Hand(seat), group)
            .unwrap_or(group);
        if self.may_reveal_first_draw(seat) {
            self.players[seat].revealed_draw_cards.push(group);
        }
        if let Some(state) = self.players[seat].hand.find(group).map(|g| g.state.clone())
            && let crate::object::ObjectKind::Card(card_id) = &state.kind
        {
            self.log_events.push(LogEvent::Reveal {
                seat,
                card_id: card_id.clone(),
            });
        }
        self.game_events.push(GameEvent {
            kind: GameEventKind::Reveal {
                player: seat,
                card: group,
            },
            qty: Qty::ONE,
        });
        group
    }
}
