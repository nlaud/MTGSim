use mtg_ir::keyword::KeywordId;

pub fn is_hexproof_against(keywords: &[KeywordId], is_opponent: bool) -> bool {
    is_opponent && keywords.contains(&KeywordId::Hexproof)
}

pub fn is_untargetable_by(keywords: &[KeywordId], is_opponent: bool) -> bool {
    keywords.contains(&KeywordId::Shroud) || is_hexproof_against(keywords, is_opponent)
}
