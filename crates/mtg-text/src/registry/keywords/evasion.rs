use mtg_ir::keyword::KeywordId;

pub fn parse(word: &str) -> Option<KeywordId> {
    match word {
        "flying" => Some(KeywordId::Flying),
        "reach" => Some(KeywordId::Reach),
        "menace" => Some(KeywordId::Menace),
        "trample" => Some(KeywordId::Trample),
        _ => None,
    }
}
