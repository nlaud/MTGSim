use mtg_ir::keyword::KeywordId;

pub fn parse(word: &str) -> Option<KeywordId> {
    match word {
        "first strike" => Some(KeywordId::FirstStrike),
        "double strike" => Some(KeywordId::DoubleStrike),
        "deathtouch" => Some(KeywordId::Deathtouch),
        "lifelink" => Some(KeywordId::Lifelink),
        "vigilance" => Some(KeywordId::Vigilance),
        "haste" => Some(KeywordId::Haste),
        "defender" => Some(KeywordId::Defender),
        _ => None,
    }
}
