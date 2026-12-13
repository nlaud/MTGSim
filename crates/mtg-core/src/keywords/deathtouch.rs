use mtg_ir::keyword::KeywordId;

pub fn has_deathtouch(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::Deathtouch)
}
