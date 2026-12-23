use mtg_ir::card_face::CardFace;
use mtg_ir::continuous::ALL_CREATURE_TYPES;
use mtg_ir::keyword::KeywordId;

pub(crate) fn with_every_creature_type(mut face: CardFace) -> CardFace {
    if face.keywords.contains(&KeywordId::Changeling) {
        add_every_creature_type(&mut face.subtypes);
    }
    face
}

pub(crate) fn add_every_creature_type(subtypes: &mut Vec<String>) {
    if !subtypes.iter().any(|subtype| subtype == ALL_CREATURE_TYPES) {
        subtypes.push(ALL_CREATURE_TYPES.to_string());
    }
}
