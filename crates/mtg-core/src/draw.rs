use crate::events::{GameEvent, GameEventKind};
use crate::game::*;
use crate::object::{GroupId, ObjectKind};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::turn::Step;
use crate::zone::ZoneId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterruptedDraw {
    commander_card: String,
    cards_left: usize,
}

impl Game {
    pub(crate) fn finish_interrupted_draw(&mut self, seat: usize, draw: InterruptedDraw) {
        self.note_drawn(seat, vec![draw.commander_card]);
        if self.waiting_draws.is_empty() {
            self.raw_draw_cards(seat, draw.cards_left);
        } else if draw.cards_left > 0 {
            let rest = crate::keywords::dredge::WaitingDraw {
                seat,
                count: draw.cards_left,
            };
            self.waiting_draws.insert(0, rest);
        }
    }

    pub fn draw_cards(&mut self, seat: usize, count: usize) {
        let step_pattern = match self.step {
            Step::Upkeep => Some(mtg_ir::trigger::StepPattern::BeginningOfUpkeep),
            Step::Draw => Some(mtg_ir::trigger::StepPattern::BeginningOfDraw),
            Step::PreCombatMain => Some(mtg_ir::trigger::StepPattern::BeginningOfPreCombatMain),
            Step::PostCombatMain => Some(mtg_ir::trigger::StepPattern::BeginningOfPostCombatMain),
            Step::EndStep => Some(mtg_ir::trigger::StepPattern::BeginningOfEndStep),
            _ => None,
        };
        self.apply_and_execute_event(PendingEvent::Draw {
            player: seat,
            count,
            step: step_pattern,
            action: None,
        });
    }

    pub fn raw_draw_cards(&mut self, seat: usize, count: usize) {
        if count == 0 || self.players[seat].lost || self.dredge_takes_over(seat, count) {
            return;
        }
        self.draw_without_dredge(seat, count);
    }

    pub(crate) fn draw_without_dredge(&mut self, seat: usize, count: usize) {
        let mut remaining = count;
        while remaining > 0 {
            let Some(found) = self.commander_in_top_of_library(seat, remaining) else {
                break;
            };
            self.draw_plain(seat, found.cards_above);
            remaining -= found.cards_above;
            let event = PendingEvent::ZoneChange {
                under: None,
                object: found.group,
                from: ZoneId::Library(seat),
                to: ZoneId::Hand(seat),
                qty: Qty::ONE,
            };
            if self.intercept_commander_zone_change(event).is_some() {
                self.draw_plain(seat, 1);
            } else {
                if let Some(pending) = self.last_command_zone_question_mut() {
                    pending.interrupted_draw = Some(InterruptedDraw {
                        commander_card: found.card_id,
                        cards_left: remaining - 1,
                    });
                }
                return;
            }
            remaining -= 1;
        }
        self.draw_plain(seat, remaining);
    }

    pub(crate) fn draw_plain(&mut self, seat: usize, count: usize) {
        let count = count.min(self.draws_allowed(seat));
        if count == 0 {
            return;
        }
        let mut next_gid = self.next_group_id;
        let drawn = self.players[seat].library.pop_top(count, || {
            let id = GroupId(next_gid);
            next_gid += 1;
            id
        });
        self.next_group_id = next_gid;
        let total_drawn = drawn.iter().fold(Qty::ZERO, |acc, g| acc + &g.qty);
        if total_drawn < Qty::from(count) {
            self.players[seat].drew_from_empty = true;
        }

        let mut card_ids = Vec::new();
        let first_of_turn = self.players[seat].cards_drawn_this_turn == 0;
        let mut first_group = None;
        for mut group in drawn {
            let gid = self.gen_group_id();
            // Rule 121.8: a card drawn while casting a spell or activating an ability stays face
            // down until the player finishes paying for it.
            if self.pending_cast.is_some() {
                group.state.face_down = true;
            }
            if let ObjectKind::Card(ref cid) = group.state.kind {
                let copies = group.qty.to_usize().unwrap_or(1);
                card_ids.extend(std::iter::repeat_n(cid.clone(), copies));
            }
            let inserted = self.players[seat].hand.insert(
                group.state,
                group.qty,
                crate::PilePin::Unpinned,
                gid,
            );
            first_group.get_or_insert(inserted);
        }
        if first_of_turn && let Some(group) = first_group {
            self.note_first_draw(seat, group);
        }

        self.note_drawn(seat, card_ids);
        self.offer_pending_reveal();
    }

    pub(crate) fn note_drawn(&mut self, seat: usize, card_ids: Vec<String>) {
        let total = card_ids.len();
        if total > 0 {
            self.players[seat].cards_drawn_this_turn += total;
            self.log_events.push(LogEvent::Draw {
                seat,
                count: total,
                card_ids,
            });
            self.game_events.push(GameEvent {
                kind: GameEventKind::DrawCard { player: seat },
                qty: Qty::from(total),
            });
        }
    }
}
