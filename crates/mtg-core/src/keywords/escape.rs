use crate::card_abilities::KeywordCast;
use crate::game::Game;
use crate::object::Group;
use crate::zone::ZoneId;
use mtg_ir::card_face::CardFace;
use mtg_ir::keyword::KeywordId;

impl Game {
    pub(crate) fn escape_casts(
        &self,
        seat: usize,
        card: &Group,
        face: &CardFace,
    ) -> Vec<KeywordCast> {
        if face.is_land() {
            return Vec::new();
        }
        self.keyword_casts(card, ZoneId::Graveyard(seat), KeywordId::Escape)
    }
}
