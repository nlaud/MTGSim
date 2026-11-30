//! Menace (rule 702.111).

use mtg_ir::keyword::KeywordId;

/// Minimum number of blockers required to block this creature (menace, rule 702.111b).
pub fn min_blockers(attacker_kws: &[KeywordId]) -> usize {
    if attacker_kws.contains(&KeywordId::Menace) {
        2
    } else {
        1
    }
}
