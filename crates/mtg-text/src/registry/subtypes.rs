//! Runtime registry of creature, land, artifact and other subtype words.
//!
//! The words are never committed. They are learned at run time from the type lines of the
//! cards that were loaded (the local card database, or the card being parsed), so adding a
//! new subtype to the game needs no change here.

use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

fn store() -> &'static RwLock<HashMap<String, String>> {
    static STORE: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();
    STORE.get_or_init(|| RwLock::new(HashMap::new()))
}

/// Registers one subtype by its capitalized name, e.g. "Elf".
pub fn register_subtype(name: &str) {
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    let key = name.to_lowercase();
    if let Ok(read) = store().read()
        && read.contains_key(&key)
    {
        return;
    }
    if let Ok(mut write) = store().write() {
        write.insert(key, name.to_string());
    }
}

/// Registers every subtype named on a type line such as "Legendary Creature - Elf Druid".
/// A type line of a multi-face card ("A // B") is handled face by face.
pub fn register_type_line(type_line: &str) {
    for face in type_line.split("//") {
        let mut halves = face.split(['-', '\u{2014}']);
        let _types = halves.next();
        if let Some(subtypes) = halves.next() {
            for word in subtypes.split_whitespace() {
                register_subtype(word);
            }
        }
    }
}

/// Number of registered subtypes.
pub fn subtype_count() -> usize {
    store().read().map(|m| m.len()).unwrap_or(0)
}

/// Looks up a (possibly plural) word and returns the registered subtype name.
pub fn lookup_subtype(word: &str) -> Option<String> {
    let lower = word.to_lowercase();
    let read = store().read().ok()?;
    let mut candidates: Vec<String> = vec![lower.clone()];
    if let Some(stem) = lower.strip_suffix("ves") {
        candidates.push(format!("{stem}f"));
        candidates.push(format!("{stem}fe"));
    }
    if let Some(stem) = lower.strip_suffix("ies") {
        candidates.push(format!("{stem}y"));
    }
    if let Some(stem) = lower.strip_suffix("es") {
        candidates.push(stem.to_string());
    }
    if let Some(stem) = lower.strip_suffix('s') {
        candidates.push(stem.to_string());
    }
    candidates.iter().find_map(|c| read.get(c).cloned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn learns_subtypes_from_type_lines_and_plurals() {
        register_type_line("Legendary Creature - Quillfolk Scribe");
        register_type_line("Creature - Hollowwolf // Instant");
        assert_eq!(lookup_subtype("quillfolk").as_deref(), Some("Quillfolk"));
        assert_eq!(lookup_subtype("Scribes").as_deref(), Some("Scribe"));
        assert_eq!(
            lookup_subtype("Hollowwolves").as_deref(),
            Some("Hollowwolf")
        );
        assert_eq!(lookup_subtype("unknownword"), None);
    }
}
