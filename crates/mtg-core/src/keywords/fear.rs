use crate::continuous::ComputedCharacteristics;
use mtg_ir::card_type::CardType;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::Color;

pub fn can_block_fear(
    attacker: &ComputedCharacteristics,
    blocker: &ComputedCharacteristics,
) -> bool {
    !attacker.has_keyword(KeywordId::Fear)
        || blocker.card_types.contains(&CardType::Artifact)
        || blocker.colors.contains(&Color::Black)
}
