use crate::card_abilities::KeywordCast;
use crate::catalog::CardDef;
use crate::decision::FaceOption;
use crate::game::Game;
use crate::object::Group;
use crate::zone::ZoneId;
use mtg_ir::card_face::CardFace;
use mtg_ir::keyword::KeywordId;

const BACK: usize = 1;

pub(crate) const fn casts_the_back_face(keyword: KeywordId) -> bool {
    matches!(keyword, KeywordId::Disturb | KeywordId::MoreThanMeetsTheEye)
}

pub(crate) fn as_option(opt: &FaceOption, cast: KeywordCast, def: &CardDef) -> FaceOption {
    let back = def
        .faces
        .get(BACK)
        .filter(|_| casts_the_back_face(cast.keyword));
    FaceOption {
        mana_cost: Some(cast.mana()),
        keyword_cast: Some(cast),
        face_index: if back.is_some() { BACK } else { opt.face_index },
        name: back.map_or_else(|| opt.name.clone(), |back| back.name.clone()),
        ..opt.clone()
    }
}

pub(crate) fn face_cast_with<'a>(
    def: &'a CardDef,
    face: &'a CardFace,
    casts: &[KeywordCast],
) -> &'a CardFace {
    let transformed =
        !casts.is_empty() && casts.iter().all(|cast| casts_the_back_face(cast.keyword));
    def.faces.get(BACK).filter(|_| transformed).unwrap_or(face)
}

impl Game {
    pub(crate) fn disturb_casts(&self, seat: usize, card: &Group) -> Vec<KeywordCast> {
        if !self.may_have_keyword(KeywordId::Disturb)
            || !crate::multiface::is_double_faced(self, &card.state)
        {
            return Vec::new();
        }
        self.keyword_casts(card, ZoneId::Graveyard(seat), KeywordId::Disturb)
    }
}
