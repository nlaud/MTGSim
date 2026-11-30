//! Registry for keyword abilities.
//!
//! Each keyword family has its own small file in `keywords/`.
//! Adding a keyword adds one line to the `match` of one family file.
//! Adding a family adds one module and one line to `FAMILIES`.

mod casting;
mod combat;
mod evasion;
mod protection;

use mtg_ir::keyword::KeywordId;
pub use mtg_ir::keyword::is_deckbuilding_keyword;

type FamilyParser = fn(&str) -> Option<KeywordId>;

/// One parser per keyword family.
const FAMILIES: &[FamilyParser] = &[
    evasion::parse,
    combat::parse,
    protection::parse,
    casting::parse,
];

pub fn parse_keyword(word: &str) -> Option<KeywordId> {
    FAMILIES.iter().find_map(|family| family(word))
}
