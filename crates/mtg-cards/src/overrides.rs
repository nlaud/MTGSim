//! Override definitions for cards whose text cannot be parsed yet.

use std::collections::HashMap;
use std::sync::LazyLock;

static OVERRIDES_JSON: &str = include_str!("../overrides/overrides.json");

static OVERRIDES_MAP: LazyLock<HashMap<String, mtg_ir::CardFace>> = LazyLock::new(|| {
    serde_json::from_str(OVERRIDES_JSON).expect("overrides.json must be a valid CardFace map")
});

/// Returns all overrides mapped from Oracle ID to IR CardFace.
pub fn load_overrides() -> &'static HashMap<String, mtg_ir::CardFace> {
    &OVERRIDES_MAP
}

/// Returns an override CardFace for the given Oracle ID if one exists.
pub fn get_override(oracle_id: &str) -> Option<mtg_ir::CardFace> {
    OVERRIDES_MAP.get(oracle_id).cloned()
}

/// Checks whether an override exists for the given Oracle ID.
pub fn has_override(oracle_id: &str) -> bool {
    OVERRIDES_MAP.contains_key(oracle_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_overrides_do_not_exceed_baseline() {
        let baseline_str = include_str!("../overrides/baseline-count.txt");
        let baseline: usize = baseline_str
            .trim()
            .parse()
            .expect("valid integer in baseline-count.txt");
        let count = load_overrides().len();
        assert!(
            count <= baseline,
            "Overrides count ({count}) exceeds baseline ({baseline})"
        );
    }

    #[test]
    fn test_invented_override_entry_exists() {
        let entry = get_override("00000000-0000-0000-0000-000000000001")
            .expect("invented test override must exist");
        assert_eq!(entry.card_types, vec![mtg_ir::CardType::Creature]);
        assert_eq!(entry.subtypes, vec!["Bear".to_string()]);
        assert_eq!(entry.power, Some(2));
        assert_eq!(entry.toughness, Some(2));
    }
}
