use mtg_ir::card_type::CardType;
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::Color;

pub fn can_block_intimidate(
    attacker_keywords: &[KeywordId],
    attacker_colors: &[Color],
    blocker_types: &[CardType],
    blocker_colors: &[Color],
) -> bool {
    if !attacker_keywords.contains(&KeywordId::Intimidate) {
        return true;
    }
    if blocker_types.contains(&CardType::Artifact) {
        return true;
    }
    attacker_colors.iter().any(|c| blocker_colors.contains(c))
}
