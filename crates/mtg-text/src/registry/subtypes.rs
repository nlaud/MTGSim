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
    if mtg_ir::card_type::is_creature_type(name) {
        insert_into(creature_store(), name);
    }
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
    let read = creature_store().read().ok()?;
    singulars_of(&key)
        .into_iter()
        .chain([key])
        .find_map(|name| read.get(&name).cloned())
}

pub fn all_creature_subtypes() -> Vec<String> {
    let Ok(read) = creature_store().read() else {
        return Vec::new();
    };
    let is_plural_of_another = |name: &str| {
        singulars_of(name)
            .iter()
            .any(|singular| read.contains_key(singular))
    };
    let mut all: Vec<String> = read
        .iter()
        .filter(|(key, _)| !is_plural_of_another(key))
        .map(|(_, name)| name.clone())
        .collect();
    all.sort();
    all
}

pub fn subtype_count() -> usize {
    store().read().map(|m| m.len()).unwrap_or(0)
}

/// The type that a word names. A plural names the type itself, also when one card has the plural
/// printed as its type.
pub fn lookup_subtype(word: &str) -> Option<String> {
    let lower = word.to_lowercase();
    let read = store().read().ok()?;
    singulars_of(&lower)
        .into_iter()
        .chain([lower])
        .find_map(|name| read.get(&name).cloned())
}

fn singulars_of(lower: &str) -> Vec<String> {
    let mut singulars = Vec::new();
    if let Some(stem) = lower.strip_suffix("ves") {
        singulars.push(format!("{stem}f"));
        singulars.push(format!("{stem}fe"));
    }
    if let Some(stem) = lower.strip_suffix("ies") {
        singulars.push(format!("{stem}y"));
    }
    if let Some(stem) = lower.strip_suffix("es") {
        singulars.push(stem.to_string());
    }
    if let Some(stem) = lower.strip_suffix('s') {
        singulars.push(stem.to_string());
    }
    singulars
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

    #[test]
    fn a_plural_names_the_type_also_when_a_card_has_the_plural_as_its_type() {
        register_type_line("Creature - Bogwolves");
        register_type_line("Creature - Bogwolf");
        assert_eq!(lookup_subtype("Bogwolves").as_deref(), Some("Bogwolf"));
        assert_eq!(
            lookup_creature_subtype("Bogwolves").as_deref(),
            Some("Bogwolf")
        );
        let all = all_creature_subtypes();
        assert!(all.contains(&"Bogwolf".to_string()));
        assert!(!all.contains(&"Bogwolves".to_string()));
    }

    #[test]
    fn a_subtype_of_another_card_type_on_a_creature_is_no_creature_type() {
        register_type_line("Enchantment Creature - Saga Quillfolk");
        register_type_line("Land Creature - Forest Quillfolk");
        assert_eq!(lookup_subtype("Sagas").as_deref(), Some("Saga"));
        assert_eq!(lookup_creature_subtype("Saga"), None);
        assert_eq!(lookup_creature_subtype("Forest"), None);
        assert!(!all_creature_subtypes().contains(&"Saga".to_string()));
    }
}
