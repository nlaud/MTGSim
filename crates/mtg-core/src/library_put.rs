//! Putting cards into a library at a position (rules 401.7 and 400.12).

use crate::game::Game;
use crate::object::{Group, GroupId, TargetChoice};
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::effect::LibraryPosition;

impl Game {
    /// Moves each targeted graveyard card into its owner's library at `position`.
    pub(crate) fn put_targets_in_library(
        &mut self,
        position: LibraryPosition,
        context: &ResolutionContext,
    ) {
        let mut landed_cards: Vec<(usize, GroupId)> = Vec::new();
        for t in context.current_targets.clone() {
            let TargetChoice::Object(gid) = t else {
                continue;
            };
            let Some(owner) = self
                .players
                .iter()
                .position(|p| p.graveyard.find(gid).is_some())
            else {
                continue;
            };
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                object: gid,
                from: ZoneId::Graveyard(owner),
                to: ZoneId::Library(owner),
                qty: crate::qty::Qty::ONE,
            });
            let Some((ZoneId::Library(seat), landed)) = self.lki.moved_to(gid) else {
                continue;
            };
            self.place_in_library(seat, landed, position);
            landed_cards.push((seat, landed));
        }
        // Cards put in a specific position at the same time are arranged by their owner
        // (rule 401.4).
        if let Some(&(seat, _)) = landed_cards.first() {
            let ids: Vec<GroupId> = landed_cards
                .iter()
                .filter(|(s, _)| *s == seat)
                .map(|(_, g)| *g)
                .collect();
            self.note_library_block(seat, &ids);
        }
    }

    /// Moves the group `landed`, which sits on top of a library, to its place. A position
    /// deeper than the library takes the bottom (rule 401.7).
    fn place_in_library(&mut self, seat: usize, landed: GroupId, position: LibraryPosition) {
        let from_top = match position {
            LibraryPosition::FromTop(n) => n.saturating_sub(1) as usize,
            LibraryPosition::Bottom => usize::MAX,
        };
        if from_top == 0 {
            return;
        }
        let Some(idx) = self.players[seat]
            .library
            .runs
            .iter()
            .position(|g| g.id == landed)
        else {
            return;
        };
        let group: Group = self.players[seat].library.runs.remove(idx);
        // The moved card is one card of the group; a larger group would split first.
        let rest = self.players[seat].library.total_count();
        let rest = rest.to_usize().unwrap_or(usize::MAX);
        if from_top >= rest {
            self.players[seat].library.push_bottom(group);
            return;
        }
        // Walk to the run that holds card number `from_top`, splitting it when the card
        // goes into the middle of a run.
        let mut seen = 0usize;
        let mut at = self.players[seat].library.runs.len();
        let new_id = self.gen_group_id();
        for i in 0..self.players[seat].library.runs.len() {
            let run = self.players[seat].library.runs[i].clone();
            let size = run.qty.to_usize().unwrap_or(usize::MAX);
            if seen + size > from_top {
                at = i;
                if seen < from_top {
                    let first = from_top - seen;
                    let tail_qty = &run.qty - &crate::qty::Qty::from(first);
                    let mut tail = run.clone();
                    tail.id = new_id;
                    tail.qty = tail_qty;
                    self.players[seat].library.runs[i].qty = crate::qty::Qty::from(first);
                    self.players[seat].library.runs.insert(i + 1, tail);
                    at = i + 1;
                }
                break;
            }
            seen += size;
        }
        self.players[seat].library.runs.insert(at, group);
    }
}
