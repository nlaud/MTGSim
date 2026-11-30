//! Vigilance (rule 702.20).

use mtg_ir::keyword::KeywordId;

/// Checks if attacking causes the creature to tap (vigilance, rule 702.20b).
pub fn taps_on_attack(keywords: &[KeywordId]) -> bool {
    !keywords.contains(&KeywordId::Vigilance)
}
