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
    Kindred,
    Dungeon,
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

/// The basic land types (rule 205.3i).
pub const BASIC_LAND_TYPES: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];

/// The mana ability a land has for a basic land type, as in "{T}: Add {W}" for Plains
/// (rule 305.6). None for any other subtype.
pub fn basic_land_mana_ability(subtype: &str) -> Option<crate::Ability> {
    use crate::mana::ManaCost;
    let mut cost = ManaCost::default();
    match subtype {
        "Plains" => cost.white = 1,
        "Island" => cost.blue = 1,
        "Swamp" => cost.black = 1,
        "Mountain" => cost.red = 1,
        "Forest" => cost.green = 1,
        _ => return None,
    }
    Some(crate::Ability::Activated {
        costs: vec![crate::Cost::Tap],
        effects: vec![crate::Effect::AddMana {
            player: crate::PlayerRef::You,
            mana: crate::ManaProduction::Fixed(cost),
        }],
        is_mana_ability: true,
        restrictions: Vec::new(),
    })
}
