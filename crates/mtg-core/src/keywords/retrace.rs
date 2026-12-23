use crate::card_abilities::KeywordCast;
use crate::game::Game;
use crate::object::Group;
use crate::zone::ZoneId;
use mtg_ir::ability::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::{Cost, HandCardAction};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;

impl Game {
    pub(crate) fn retrace_cast(
        &self,
        seat: usize,
        card: &Group,
        face: &CardFace,
    ) -> Option<KeywordCast> {
        if !self
            .abilities_in_zone(card, ZoneId::Graveyard(seat))
            .contains(&Ability::Keyword(KeywordId::Retrace))
        {
            return None;
        }
        Some(KeywordCast {
            keyword: KeywordId::Retrace,
            cost: vec![
                Cost::Mana(face.mana_cost.clone()?),
                Cost::HandCard {
                    filter: Filter::HasType(CardType::Land),
                    action: HandCardAction::Discard,
                },
            ],
            sacrifice: None,
        })
    }
}
