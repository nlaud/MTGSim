use crate::continuous::ComputedCharacteristics;
use mtg_ir::keyword::KeywordId;

pub fn can_block_horsemanship(
    attacker: &ComputedCharacteristics,
    blocker: &ComputedCharacteristics,
) -> bool {
    !attacker.has_keyword(KeywordId::Horsemanship) || blocker.has_keyword(KeywordId::Horsemanship)
}
