use crate::game::Game;
use mtg_ir::card_face::CardFace;
use mtg_ir::keyword::KeywordId;

impl Game {
    pub(crate) fn undaunted_reduction(&self, seat: usize, card_id: &str, face: &CardFace) -> u32 {
        let times = self
            .keyword_abilities_of_spell(seat, card_id, face, KeywordId::Undaunted)
            .len();
        let opponents = self
            .players
            .iter()
            .enumerate()
            .filter(|(other, player)| *other != seat && !player.lost)
            .count();
        u32::try_from(times * opponents).unwrap_or(u32::MAX)
    }
}
