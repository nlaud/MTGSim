use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

fn store() -> &'static RwLock<HashMap<String, String>> {
    static STORE: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();
    STORE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn creature_store() -> &'static RwLock<HashMap<String, String>> {
    static STORE: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();
    STORE.get_or_init(|| RwLock::new(HashMap::new()))
}

fn insert_into(map: &RwLock<HashMap<String, String>>, name: &str) {
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    let key = name.to_lowercase();
    if let Ok(read) = map.read()
        && read.contains_key(&key)
    {
        return;
    }
    if let Ok(mut write) = map.write() {
        write.insert(key, name.to_string());
    }
}

pub fn register_subtype(name: &str) {
    insert_into(store(), name);
}

pub fn register_creature_subtype(name: &str) {
    insert_into(creature_store(), name);
}

pub fn register_type_line(type_line: &str) {
    for face in type_line.split("//") {
        let mut halves = face.split(['-', '\u{2014}']);
        let types = halves.next().unwrap_or("");
        let is_creature_or_kindred = types
            .split_whitespace()
            .any(|w| w.eq_ignore_ascii_case("creature") || w.eq_ignore_ascii_case("kindred"));
        if let Some(subtypes) = halves.next() {
            let words: Vec<&str> = subtypes.split_whitespace().collect();
            let mut i = 0;
            while i < words.len() {
                if words[i].eq_ignore_ascii_case("time")
                    && words
                        .get(i + 1)
                        .is_some_and(|w| w.eq_ignore_ascii_case("lord"))
                {
                    register_subtype("Time Lord");
                    if is_creature_or_kindred {
                        register_creature_subtype("Time Lord");
                    }
                    i += 2;
                    continue;
                }
                register_subtype(words[i]);
                if is_creature_or_kindred {
                    register_creature_subtype(words[i]);
                }
                i += 1;
            }
        }
    }
}

pub fn lookup_creature_subtype(word: &str) -> Option<String> {
    let key = word.trim().to_lowercase();
    creature_store().read().ok()?.get(&key).cloned()
}

pub fn all_creature_subtypes() -> Vec<String> {
    let Ok(read) = creature_store().read() else {
        return Vec::new();
    };
    let mut all: Vec<String> = read.values().cloned().collect();
    all.sort();
    all
}

pub fn subtype_count() -> usize {
    store().read().map(|m| m.len()).unwrap_or(0)
}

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

pub(crate) fn lookup_or_capitalized_subtype(lower: &str, source: Option<&str>) -> Option<String> {
    if let Some(known) = lookup_subtype(lower) {
        return Some(known);
    }
    let is_capitalized_word = source.is_some_and(|w| w.starts_with(|c: char| c.is_uppercase()))
        && !lower.is_empty()
        && lower.chars().all(|c| c.is_alphabetic() || c == '-');
    if !is_capitalized_word {
        return None;
    }
    let mut chars = lower.chars();
    let first = chars.next()?.to_uppercase().collect::<String>();
    Some(first + chars.as_str())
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
