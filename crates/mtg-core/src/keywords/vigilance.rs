use mtg_ir::keyword::KeywordId;

pub fn taps_on_attack(keywords: &[KeywordId]) -> bool {
    !keywords.contains(&KeywordId::Vigilance)
}
