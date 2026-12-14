use mtg_ir::keyword::KeywordId;

pub fn has_first_strike_damage(keywords: &[KeywordId]) -> bool {
    keywords.contains(&KeywordId::FirstStrike) || keywords.contains(&KeywordId::DoubleStrike)
}

pub fn has_regular_combat_damage(keywords: &[KeywordId]) -> bool {
    !keywords.contains(&KeywordId::FirstStrike) || keywords.contains(&KeywordId::DoubleStrike)
}
