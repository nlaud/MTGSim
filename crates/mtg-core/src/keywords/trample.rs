use mtg_ir::keyword::KeywordId;

pub fn has_trample(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::Trample)
}

pub fn has_trample_over_planeswalkers(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::TrampleOverPlaneswalkers)
}
