//! Deathtouch (rule 702.2).

use mtg_ir::keyword::KeywordId;

/// Checks if a source has deathtouch (rule 702.2).
pub fn has_deathtouch(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::Deathtouch)
}
