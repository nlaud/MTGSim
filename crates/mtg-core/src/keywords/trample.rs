//! Trample (rule 702.19).

use mtg_ir::keyword::KeywordId;

/// Checks if a source has trample (rule 702.19).
pub fn has_trample(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::Trample)
}
