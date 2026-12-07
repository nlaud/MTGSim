//! Interchangeable names (rule 201.3): cards with different English names that the game treats
//! as having the same name, for the rules and for deck building.

use std::collections::HashMap;

fn fold(text: &str) -> String {
    text.trim().to_lowercase()
}

fn link(map: &mut HashMap<String, String>, a: &str, b: &str) {
    let (a, b) = (fold(a), fold(b));
    let root_a = map.get(&a).cloned().unwrap_or_else(|| a.clone());
    let root_b = map.get(&b).cloned().unwrap_or_else(|| b.clone());
    let root = root_a.clone().min(root_b.clone());
    for v in map.values_mut() {
        if *v == root_a || *v == root_b {
            *v = root.clone();
        }
    }
    map.insert(a, root.clone());
    map.insert(b, root.clone());
    map.insert(root_a, root.clone());
    map.insert(root_b, root);
}

/// Builds an immutable canonical-key map from `(a, b)` pairs, ignoring letter case.
pub fn build_canonical_map<'a, I>(pairs: I) -> HashMap<String, String>
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    let mut map = HashMap::new();
    for (a, b) in pairs {
        link(&mut map, a, b);
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linked_names_share_one_key() {
        let map = build_canonical_map([
            ("Test Ifa", "Test Ifb"),
            ("Test Ifb", "Test Ifc"),
            ("Test Other", "Test Unrelated"),
        ]);
        assert_eq!(map.get("test ifa"), map.get("test ifc"));
        assert_ne!(map.get("test ifa"), map.get("test other"));
        assert_eq!(map.get("missing"), None);
    }
}
