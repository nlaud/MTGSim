use mtg_ir::keyword::KeywordId;

pub fn parse(word: &str) -> Option<KeywordId> {
    match word {
        "hexproof" => Some(KeywordId::Hexproof),
        "shroud" => Some(KeywordId::Shroud),
        "indestructible" => Some(KeywordId::Indestructible),
        _ => None,
    }
}
