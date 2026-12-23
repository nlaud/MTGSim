use super::amplify::share_a_creature_type;
use crate::game::Game;
use crate::object::GroupId;
use mtg_ir::card_face::CardFace;

impl Game {
    pub(crate) fn note_types_that_damaged_a_player(&mut self, source: GroupId) {
        let Some(group) = self.battlefield.find(source) else {
            return;
        };
        let controller = self.effective_controller(group);
        let types = self.with_characteristics(group, |c| c.subtypes.clone());
        self.tally_mut(controller)
            .types_that_damaged_a_player
            .extend(types);
    }

    pub(crate) fn may_prowl(&self, seat: usize, face: &CardFace) -> bool {
        let damaged: Vec<String> = self.players[seat]
            .tally
            .types_that_damaged_a_player
            .iter()
            .cloned()
            .collect();
        share_a_creature_type(&face.subtypes, &damaged)
    }
}
