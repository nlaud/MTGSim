use crate::continuous::ComputedCharacteristics;
use mtg_ir::keyword::KeywordId;

pub fn can_block_skulk(
    attacker: &ComputedCharacteristics,
    blocker: &ComputedCharacteristics,
) -> bool {
    !attacker.has_keyword(KeywordId::Skulk)
        || blocker.power.unwrap_or(0) <= attacker.power.unwrap_or(0)
}
