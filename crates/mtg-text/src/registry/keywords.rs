//! Registry for keyword abilities.

use mtg_ir::keyword::KeywordId;
pub use mtg_ir::keyword::is_deckbuilding_keyword;

pub fn parse_keyword(word: &str) -> Option<KeywordId> {
    match word {
        "flying" => Some(KeywordId::Flying),
        "first strike" => Some(KeywordId::FirstStrike),
        "double strike" => Some(KeywordId::DoubleStrike),
        "deathtouch" => Some(KeywordId::Deathtouch),
        "haste" => Some(KeywordId::Haste),
        "vigilance" => Some(KeywordId::Vigilance),
        "trample" => Some(KeywordId::Trample),
        "reach" => Some(KeywordId::Reach),
        "lifelink" => Some(KeywordId::Lifelink),
        "menace" => Some(KeywordId::Menace),
        "defender" => Some(KeywordId::Defender),
        "hexproof" => Some(KeywordId::Hexproof),
        "shroud" => Some(KeywordId::Shroud),
        "indestructible" => Some(KeywordId::Indestructible),
        "flash" => Some(KeywordId::Flash),
        "fuse" => Some(KeywordId::Fuse),
        _ => None,
    }
}
