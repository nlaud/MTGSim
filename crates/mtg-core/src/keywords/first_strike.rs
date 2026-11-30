//! First strike and double strike (rules 702.7, 702.4).

use mtg_ir::keyword::KeywordId;

/// Checks if a creature deals combat damage in the first strike damage step.
pub fn has_first_strike_damage(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::FirstStrike) || keywords.contains(&KeywordId::DoubleStrike)
}

/// Checks if a creature deals combat damage in the regular combat damage step.
pub fn has_regular_combat_damage(keywords: &[KeywordId]) -> bool {
    !keywords.contains(&KeywordId::FirstStrike) || keywords.contains(&KeywordId::DoubleStrike)
}
