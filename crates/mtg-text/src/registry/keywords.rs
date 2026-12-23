use mtg_ir::keyword::KeywordId;
pub use mtg_ir::keyword::is_deckbuilding_keyword;

pub fn parse_keyword(word: &str) -> Option<KeywordId> {
    KeywordId::from_name(word).filter(|keyword| keyword.is_word())
}
