//! Drawing cards (rule 121).

use crate::events::{GameEvent, GameEventKind};
use crate::game::*;
use crate::object::{GroupId, ObjectKind};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::turn::Step;
use crate::zone::ZoneId;

impl Game {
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
        if count == 0 || self.players[seat].lost {
            return;
        }
        let mut remaining = count;
        while remaining > 0 {
            // A commander that would be drawn into its owner's hand may go to the command zone
            // instead, which its owner chooses (rule 903.9b). The rest of the draw waits.
            let Some((above, commander)) = self.commander_in_top_of_library(seat, remaining) else {
                break;
            };
            self.draw_plain(seat, above);
            remaining -= above;
            let event = PendingEvent::ZoneChange {
                object: commander,
                from: ZoneId::Library(seat),
                to: ZoneId::Hand(seat),
                qty: Qty::ONE,
            };
            if self.intercept_commander_zone_change(event).is_some() {
                self.draw_plain(seat, 1);
            } else {
                if let Some(pending) = self.last_command_zone_question_mut() {
                    pending.draw_remaining = Some(remaining - 1);
                }
                return;
            }
            remaining -= 1;
        }
        self.draw_plain(seat, remaining);
    }

    /// Draws cards from the top of a library into a hand, with no commander question.
    pub(crate) fn draw_plain(&mut self, seat: usize, count: usize) {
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
        for group in drawn {
            let gid = self.gen_group_id();
            if let ObjectKind::Card(ref cid) = group.state.kind {
                card_ids.push(cid.clone());
            }
            self.players[seat]
                .hand
                .insert(group.state, group.qty, false, gid);
        }

        // A counted group of equal cards still counts every card in it.
        let total = total_drawn.to_usize().unwrap_or(card_ids.len());
        self.note_drawn(seat, card_ids, total);
    }

    /// Records that cards were drawn: the count of the turn, the log and the draw event.
    pub(crate) fn note_drawn(&mut self, seat: usize, card_ids: Vec<String>, total: usize) {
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
