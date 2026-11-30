//! Indestructible (rule 702.12).

use mtg_ir::keyword::KeywordId;

/// Checks if an object is indestructible (rule 702.12).
pub fn is_indestructible(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::Indestructible)
}
