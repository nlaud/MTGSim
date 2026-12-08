//! Card name normalization, folding, and indexing.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Checks if a card layout represents non-deck entities (tokens, emblems, etc.)
/// that should never be indexed as deckable cards.
pub fn is_ignored_layout(layout: &str) -> bool {
    IGNORED_LAYOUTS.contains(&layout)
}

/// The Scryfall layouts of the objects that are not cards a player can play.
pub const IGNORED_LAYOUTS: &[&str] = &[
    "token",
    "double_faced_token",
    "emblem",
    "art_series",
    "planar",
    "scheme",
    "vanguard",
];

/// Normalizes and folds a card name for case-insensitive, diacritic-insensitive,
/// and separator-insensitive lookup.
pub fn fold_name(name: &str) -> String {
    // 1. NFKD decomposition and strip combining marks
    let nfkd: String = name.nfkd().filter(|&c| !is_combining_mark(c)).collect();

    // 2. Normalize curly apostrophes, quotes, and slashes
    let mut cleaned = String::with_capacity(nfkd.len());
    for c in nfkd.chars() {
        match c {
            '\u{2018}' | '\u{2019}' | '\u{201B}' | '`' => cleaned.push('\''),
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => cleaned.push('"'),
            _ => cleaned.push(c),
        }
    }

    // 3. Normalize face separators: replace sequences of slashes (e.g. ///, //, /)
    // with " // " while collapsing surrounding spaces.
    let mut normalized_slashes = String::with_capacity(cleaned.len());
    let chars: Vec<char> = cleaned.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '/' {
            // Skip any consecutive slashes or spaces
            while i < chars.len() && (chars[i] == '/' || chars[i].is_whitespace()) {
                i += 1;
            }
            normalized_slashes.push_str(" // ");
        } else {
            normalized_slashes.push(chars[i]);
            i += 1;
        }
    }

    // 4. Lowercase and collapse consecutive whitespace
    let lower = normalized_slashes.to_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fold_name_diacritics_and_quotes() {
        assert_eq!(fold_name("Synthetic Café"), "synthetic cafe");
        assert_eq!(fold_name("Synthetic Dûl's Vault"), "synthetic dul's vault");
        assert_eq!(fold_name("“Synthetic! Run!”"), "\"synthetic! run!\"");
        assert_eq!(fold_name("Synthetic’s Defeat"), "synthetic's defeat");
    }

    #[test]
    fn test_fold_name_slashes() {
        assert_eq!(
            fold_name("Synthetic Fire // Synthetic Ice"),
            "synthetic fire // synthetic ice"
        );
        assert_eq!(fold_name("Alpha/Beta"), "alpha // beta");
        assert_eq!(fold_name("Alpha /// Beta"), "alpha // beta");
        assert_eq!(fold_name("Alpha  //   Beta"), "alpha // beta");
    }

    #[test]
    fn test_fold_name_whitespace() {
        assert_eq!(fold_name("  Synthetic   Bear   "), "synthetic bear");
    }

    #[test]
    fn test_ignored_layouts() {
        assert!(is_ignored_layout("token"));
        assert!(is_ignored_layout("double_faced_token"));
        assert!(is_ignored_layout("emblem"));
        assert!(is_ignored_layout("art_series"));
        assert!(is_ignored_layout("planar"));
        assert!(is_ignored_layout("scheme"));
        assert!(is_ignored_layout("vanguard"));
        assert!(!is_ignored_layout("normal"));
        assert!(!is_ignored_layout("split"));
        assert!(!is_ignored_layout("transform"));
        assert!(!is_ignored_layout("modal_dfc"));
        assert!(!is_ignored_layout("adventure"));
        assert!(!is_ignored_layout("flip"));
        assert!(!is_ignored_layout("prototype"));
        assert!(!is_ignored_layout("reversible_card"));
    }
}
