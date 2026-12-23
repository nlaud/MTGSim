use crate::card_abilities::KeywordCast;
use crate::catalog::CardDef;
use crate::game::Game;
use mtg_ir::card_face::CardFace;
use mtg_ir::cost::Cost;
use mtg_ir::keyword::KeywordId;

pub(crate) fn has_aftermath(face: &CardFace) -> bool {
    face.keywords.contains(&KeywordId::Aftermath)
}

pub(crate) fn halves(def: &CardDef) -> Vec<&CardFace> {
    if def.layout == mtg_ir::CardLayout::Split && !def.faces.is_empty() {
        def.faces.iter().collect()
    } else {
        vec![&def.face]
    }
}

pub(crate) fn halves_castable_outside_graveyard(def: &CardDef) -> Vec<&CardFace> {
    halves(def)
        .into_iter()
        .filter(|face| !has_aftermath(face))
        .collect()
}

impl Game {
    pub(crate) fn aftermath_cast(&self, face: &CardFace) -> Option<KeywordCast> {
        has_aftermath(face)
            .then(|| face.mana_cost.clone())
            .flatten()
            .map(|mana| KeywordCast {
                keyword: KeywordId::Aftermath,
                cost: vec![Cost::Mana(mana)],
                sacrifice: None,
            })
    }
}
