use crate::card_abilities::KeywordCast;
use crate::game::Game;
use crate::object::Group;
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::cost::Cost;
use mtg_ir::keyword::KeywordId;

impl Game {
    fn may_use_mayhem(&self, card: &Group) -> bool {
        card.state.discarded == Some(self.turn_number)
    }

    pub(crate) fn mayhem_casts(
        &self,
        seat: usize,
        card: &Group,
        face: &CardFace,
    ) -> Vec<KeywordCast> {
        if !self.may_use_mayhem(card) || face.is_land() {
            return Vec::new();
        }
        let mut casts = self.keyword_casts(card, ZoneId::Graveyard(seat), KeywordId::Mayhem);
        casts.retain(|cast| !cast.cost.is_empty() || face.mana_cost.is_some());
        for cast in &mut casts {
            if cast.cost.is_empty() {
                cast.cost.extend(face.mana_cost.clone().map(Cost::Mana));
            }
        }
        casts
    }

    pub(crate) fn may_play_land_with_mayhem(&self, card: &Group) -> bool {
        self.may_use_mayhem(card)
            && self
                .abilities_in_zone(card, ZoneId::Graveyard(card.state.owner.0))
                .iter()
                .any(|ability| {
                    matches!(ability.as_ref(), Ability::KeywordWith(ability)
                        if ability.kind == KeywordId::Mayhem && ability.cost.is_empty())
                })
    }
}
