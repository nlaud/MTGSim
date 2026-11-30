//! Flying and reach: who may block (rules 702.9, 702.17).

use mtg_ir::keyword::KeywordId;

/// Checks if a blocker can legally block an attacker (flying, reach, rules 702.9c, 702.17b).
pub fn can_block(attacker_kws: &[KeywordId], blocker_kws: &[KeywordId]) -> bool {
    if attacker_kws.contains(&KeywordId::Flying) {
        blocker_kws.contains(&KeywordId::Flying) || blocker_kws.contains(&KeywordId::Reach)
    } else {
        true
    }
}
