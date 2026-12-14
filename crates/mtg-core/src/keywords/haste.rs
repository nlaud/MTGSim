use mtg_ir::keyword::KeywordId;

pub fn can_attack(summoning_sick: bool, keywords: &[KeywordId]) -> bool {
    if keywords.contains(&KeywordId::Defender) {
        return false;
    }
    if summoning_sick && !keywords.contains(&KeywordId::Haste) {
        return false;
    }
    true
}
