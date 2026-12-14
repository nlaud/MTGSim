use mtg_ir::keyword::KeywordId;

pub fn has_lifelink(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::Lifelink)
}
