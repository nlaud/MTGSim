//! Hexproof and shroud (rules 702.11, 702.18).

use mtg_ir::keyword::KeywordId;

/// Checks if an object has hexproof against an opponent (rule 702.11).
pub fn is_hexproof_against(keywords: &[KeywordId], is_opponent: bool) -> bool {
    is_opponent && keywords.contains(&KeywordId::Hexproof)
}

/// Checks if a spell or ability controlled by a player cannot target an object with these
/// keywords: shroud stops every player (rule 702.18b), hexproof stops the opponents of the
/// object's controller (rule 702.11b).
pub fn is_untargetable_by(keywords: &[KeywordId], is_opponent: bool) -> bool {
    keywords.contains(&KeywordId::Shroud) || is_hexproof_against(keywords, is_opponent)
}
