use crate::card_abilities::KeywordCast;
use crate::game::Game;
use crate::object::Group;
use crate::zone::ZoneId;
use mtg_ir::card_face::CardFace;
use mtg_ir::card_type::CardType;
use mtg_ir::cost::Cost;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::Value;
use mtg_ir::qty::Qty;

fn return_a_creature() -> Cost {
    Cost::ReturnToHand {
        filter: Filter::And(vec![
            Filter::HasType(CardType::Creature),
            Filter::Not(Box::new(Filter::CantBeBeamedUp)),
        ]),
        count: Value::Fixed(Qty::ONE),
    }
}

impl Game {
    pub(crate) fn beam_me_up_casts(
        &self,
        seat: usize,
        card: &Group,
        face: &CardFace,
    ) -> Vec<KeywordCast> {
        if !(face.is_instant() || face.is_sorcery())
            || !self.may_have_keyword(KeywordId::BeamMeUp)
        {
            return Vec::new();
        }
        let mut casts = self.keyword_casts(card, ZoneId::Graveyard(seat), KeywordId::BeamMeUp);
        for cast in &mut casts {
            cast.cost.push(return_a_creature());
        }
        casts
    }
}
