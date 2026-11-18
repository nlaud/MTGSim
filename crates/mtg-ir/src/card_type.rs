use serde::{Deserialize, Serialize};

/// Core card types in Magic (rule 300.1).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CardType {
    Land,
    Creature,
    Artifact,
    Enchantment,
    Planeswalker,
    Instant,
    Sorcery,
    Battle,
}

/// Supertypes in Magic (rule 205.4a).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum SuperType {
    Basic,
    Legendary,
    Snow,
    World,
}

/// Creature types that make up an outlaw (rule 700.12).
pub const OUTLAW_SUBTYPES: &[&str] = &["Assassin", "Mercenary", "Pirate", "Rogue", "Warlock"];

/// Checks if any of the given subtypes is an outlaw creature type (rule 700.12).
pub fn is_outlaw(subtypes: &[String]) -> bool {
    subtypes.iter().any(|st| {
        OUTLAW_SUBTYPES
            .iter()
            .any(|outlaw| st.eq_ignore_ascii_case(outlaw))
    })
}
