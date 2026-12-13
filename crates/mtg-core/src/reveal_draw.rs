use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::object::GroupId;
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::continuous::{ContinuousModification, PlayerScope};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingReveal {
    pub seat: usize,
    pub group: GroupId,
}

impl Game {
    pub(crate) fn may_reveal_first_draw(&self, seat: usize) -> bool {
        self.player_limited(seat, |m| match m {
            ContinuousModification::RevealFirstDraw => Some(PlayerScope::You),
            _ => None,
        })
    }

    pub(crate) fn note_first_draw(&mut self, seat: usize, group: GroupId) {
        if self.may_reveal_first_draw(seat) {
            self.pending_reveals.push(PendingReveal { seat, group });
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
                });
                return;
            }
        }
    }

    pub(crate) fn apply_reveal_drawn_card(&mut self, reveal: bool) -> Result<(), DecisionError> {
        let Some(DecisionRequest::RevealDrawnCard { seat, group }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not expecting RevealDrawnCard".to_string(),
            ));
        };
        self.pending_request = None;
        self.decision_log.push(Decision::RevealDrawnCard { reveal });
        if reveal {
            self.reveal_hand_card(seat, group);
        }
        self.offer_pending_reveal();
        if self.pending_request.is_none()
            && self.pending_cast.is_none()
            && self.pending_resolution.is_some()
        {
            self.continue_resolution();
            self.release_pins();
            if self.pending_request.is_none() && self.pending_resolution.is_none() {
                self.collect_triggers();
                if let Some(req) = self.process_pending_triggers_apnap() {
                    self.pending_request = Some(req);
                }
                self.priority_player = Some(self.active_player);
            }
        }
        Ok(())
    }

    pub(crate) fn reveal_hand_card(&mut self, seat: usize, group: GroupId) {
        let group = self.pin(ZoneId::Hand(seat), group).unwrap_or(group);
        self.players[seat].revealed_draw_cards.push(group);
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
    }
}
