//! Haste and defender: who may attack (rules 702.10, 702.3).

use mtg_ir::keyword::KeywordId;

/// Checks if an attacking creature can legally be declared as an attacker without haste.
pub fn can_attack(summoning_sick: bool, keywords: &[KeywordId]) -> bool {
    if keywords.contains(&KeywordId::Defender) {
        return false;
    }
    if summoning_sick && !keywords.contains(&KeywordId::Haste) {
        return false;
    }
    true
}
