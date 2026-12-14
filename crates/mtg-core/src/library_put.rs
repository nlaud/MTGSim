use crate::game::Game;
use crate::object::{Group, GroupId, TargetChoice};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::effect::LibraryPosition;

impl Game {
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
                under: None,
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
        if let Some(&(seat, _)) = landed_cards.first() {
            let ids: Vec<GroupId> = landed_cards
                .iter()
                .filter(|(s, _)| *s == seat)
                .map(|(_, g)| *g)
                .collect();
            self.note_library_block(seat, &ids);
        }
    }

    fn place_in_library(&mut self, seat: usize, landed: GroupId, position: LibraryPosition) {
        let from_top = match position {
            LibraryPosition::FromTop(n) => n.saturating_sub(1) as usize,
            LibraryPosition::Bottom => usize::MAX,
        };
        if from_top == 0 {
            return;
        }
        let Some(group) = self.take_one_card_from_library_run(seat, landed) else {
            return;
        };
        let split_id = self.gen_group_id();
        self.players[seat]
            .library
            .insert_at_depth(from_top, group, split_id);
    }

    fn take_one_card_from_library_run(&mut self, seat: usize, run: GroupId) -> Option<Group> {
        let size = self.players[seat].library.find(run)?.qty.clone();
        let split_id = if size == Qty::ONE {
            run
        } else {
            self.gen_group_id()
        };
        self.players[seat]
            .library
            .split_off(run, &Qty::ONE, split_id)
    }
}
