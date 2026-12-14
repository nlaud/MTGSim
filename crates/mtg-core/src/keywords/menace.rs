use mtg_ir::keyword::KeywordId;

pub fn min_blockers(attacker_kws: &[KeywordId]) -> usize {
    if attacker_kws.contains(&KeywordId::Menace) {
        2
    } else {
        1
    }
}
