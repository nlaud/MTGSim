use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

pub fn is_ignored_layout(layout: &str) -> bool {
    IGNORED_LAYOUTS.contains(&layout)
}

pub const IGNORED_LAYOUTS: &[&str] = &[
    "token",
    "double_faced_token",
    "emblem",
    "art_series",
    "planar",
    "scheme",
    "vanguard",
];

pub fn fold_name(name: &str) -> String {
    let nfkd: String = name.nfkd().filter(|&c| !is_combining_mark(c)).collect();

    let mut cleaned = String::with_capacity(nfkd.len());
    for c in nfkd.chars() {
        match c {
            '\u{2018}' | '\u{2019}' | '\u{201B}' | '`' => cleaned.push('\''),
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => cleaned.push('"'),
            _ => cleaned.push(c),
        }
    }

    let mut normalized_slashes = String::with_capacity(cleaned.len());
    let chars: Vec<char> = cleaned.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '/' {
            while i < chars.len() && (chars[i] == '/' || chars[i].is_whitespace()) {
                i += 1;
            }
            normalized_slashes.push_str(" // ");
        } else {
            normalized_slashes.push(chars[i]);
            i += 1;
        }
    }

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
