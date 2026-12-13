use mtg_ir::keyword::KeywordId;

pub fn can_block(attacker_kws: &[KeywordId], blocker_kws: &[KeywordId]) -> bool {
    if attacker_kws.contains(&KeywordId::Flying) {
        blocker_kws.contains(&KeywordId::Flying) || blocker_kws.contains(&KeywordId::Reach)
    } else {
        true
    }
}
