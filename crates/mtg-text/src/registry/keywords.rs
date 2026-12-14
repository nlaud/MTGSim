mod casting;
mod combat;
mod evasion;
mod protection;

use mtg_ir::keyword::KeywordId;
pub use mtg_ir::keyword::is_deckbuilding_keyword;

type FamilyParser = fn(&str) -> Option<KeywordId>;

const FAMILIES: &[FamilyParser] = &[
    evasion::parse,
    combat::parse,
    protection::parse,
    casting::parse,
];

pub fn parse_keyword(word: &str) -> Option<KeywordId> {
    FAMILIES.iter().find_map(|family| family(word))
}
