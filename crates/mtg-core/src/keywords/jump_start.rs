use crate::card_abilities::KeywordCast;
use crate::game::Game;
use crate::object::Group;
use crate::zone::ZoneId;
use mtg_ir::ability::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::cost::{Cost, HandCardAction};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;

impl Game {
    pub(crate) fn jump_start_cast(
        &self,
        seat: usize,
        card: &Group,
        face: &CardFace,
    ) -> Option<KeywordCast> {
        let has_jump_start = (face.is_instant() || face.is_sorcery())
            && self
                .abilities_in_zone(card, ZoneId::Graveyard(seat))
                .contains(&Ability::Keyword(KeywordId::JumpStart));
        if !has_jump_start {
            return None;
        }
        Some(KeywordCast {
            keyword: KeywordId::JumpStart,
            cost: vec![
                Cost::Mana(face.mana_cost.clone()?),
                Cost::HandCard {
                    filter: Filter::And(Vec::new()),
                    action: HandCardAction::Discard,
                },
            ],
            sacrifice: None,
        })
    }
}
