use mtg_ir::keyword::KeywordId;

pub fn parse(word: &str) -> Option<KeywordId> {
    match word {
        "flash" => Some(KeywordId::Flash),
        "fuse" => Some(KeywordId::Fuse),
        _ => None,
    }
}
