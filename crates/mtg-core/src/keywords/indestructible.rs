use mtg_ir::keyword::KeywordId;

pub fn is_indestructible(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::Indestructible)
}
