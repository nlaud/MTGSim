//! Lifelink (rule 702.15).

use mtg_ir::keyword::KeywordId;

/// Checks if a source has lifelink (rule 702.15).
pub fn has_lifelink(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::Lifelink)
}
