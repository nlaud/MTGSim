use crate::continuous::ComputedCharacteristics;
use mtg_ir::keyword::KeywordId;

pub fn can_block_shadow(
    attacker: &ComputedCharacteristics,
    blocker: &ComputedCharacteristics,
) -> bool {
    let attacker_has = attacker.has_keyword(KeywordId::Shadow);
    attacker_has == blocker.has_keyword(KeywordId::Shadow)
        || attacker_has
            && blocker
                .may_block_creatures_with
                .contains(&KeywordId::Shadow)
}
