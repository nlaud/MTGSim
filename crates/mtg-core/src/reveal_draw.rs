//! Revealing a card as it is drawn (rules 121.8 and 121.9).

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::{Game, LogEvent};
use crate::object::GroupId;
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::continuous::{ContinuousModification, PlayerScope};

/// A card a player may reveal as they drew it. It waits when another question is open or while
/// a spell is being cast (rule 121.8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingReveal {
    pub seat: usize,
    pub group: GroupId,
}

impl Game {
    /// Whether a static ability lets `seat` reveal the first card they draw each turn.
    pub(crate) fn may_reveal_first_draw(&self, seat: usize) -> bool {
        self.player_limited(seat, |m| match m {
            ContinuousModification::RevealFirstDraw => Some(PlayerScope::You),
            _ => None,
        })
    }

    /// Notes that the first card of a turn was drawn into the hand group `group`, so that a
    /// player with the ability may reveal it (rule 121.9).
    pub(crate) fn note_first_draw(&mut self, seat: usize, group: GroupId) {
        if self.may_reveal_first_draw(seat) {
            self.pending_reveals.push(PendingReveal { seat, group });
        }
    }

    /// Asks about the next waiting reveal, once no spell is being cast and no question is open.
    /// A card drawn while a spell was being cast stays face down until that spell is cast
    /// (rule 121.8).
    pub(crate) fn offer_pending_reveal(&mut self) {
        if self.pending_cast.is_some()
            || self.pending_request.is_some()
            || self.pending_reveals.is_empty()
        {
            return;
        }
        while !self.pending_reveals.is_empty() {
            let next = self.pending_reveals.remove(0);
            // The card may have left the hand since it was drawn.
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
                // The spell finished: the active player gets priority again (rule 117.3b).
                self.collect_triggers();
                if let Some(req) = self.process_pending_triggers_apnap() {
                    self.pending_request = Some(req);
                }
                self.priority_player = Some(self.active_player);
            }
        }
        Ok(())
    }

    /// Shows a card of a hand to every player and tells what triggers on it.
    pub(crate) fn reveal_hand_card(&mut self, seat: usize, group: GroupId) {
        // The revealed card is its own group, so the table can show it by itself.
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
