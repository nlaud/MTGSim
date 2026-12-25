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

pub const OUTLAW_SUBTYPES: &[&str] = &["Assassin", "Mercenary", "Pirate", "Rogue", "Warlock"];

pub fn is_outlaw(subtypes: &[String]) -> bool {
    subtypes.iter().any(|st| {
        OUTLAW_SUBTYPES
            .iter()
            .any(|outlaw| st.eq_ignore_ascii_case(outlaw))
    })
}

pub const BASIC_LAND_TYPES: [&str; 5] = ["Plains", "Island", "Swamp", "Mountain", "Forest"];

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
        keyword: None,
    })
}
const ARTIFACT_TYPES: &[&str] = &[
    "attraction",
    "blood",
    "bobblehead",
    "book",
    "clue",
    "communicator",
    "contraption",
    "equipment",
    "food",
    "fortification",
    "gold",
    "heartwood",
    "incubator",
    "infinity",
    "junk",
    "lander",
    "map",
    "mutagen",
    "powerstone",
    "spacecraft",
    "stone",
    "treasure",
    "vehicle",
    "vibranium",
];
const ENCHANTMENT_TYPES: &[&str] = &[
    "aura",
    "background",
    "cartouche",
    "case",
    "class",
    "curse",
    "plan",
    "role",
    "room",
    "rune",
    "saga",
    "shard",
    "shrine",
];
const LAND_TYPES: &[&str] = &[
    "cave",
    "desert",
    "forest",
    "gate",
    "island",
    "lair",
    "locus",
    "mine",
    "mountain",
    "plains",
    "planet",
    "power-plant",
    "sphere",
    "swamp",
    "tower",
    "town",
    "urza's",
];
const SPELL_TYPES: &[&str] = &["adventure", "arcane", "lesson", "omen", "trap"];
pub const UNDERCITY: &str = "Undercity";
const DUNGEON_TYPES: &[&str] = &["undercity"];

pub fn is_dungeon_type(subtype: &str) -> bool {
    DUNGEON_TYPES.contains(&subtype.to_ascii_lowercase().as_str())
}

/// Whether a subtype found on a creature can be a creature type (rule 205.3m). A Saga creature or
/// a Forest creature has a subtype that is no creature type.
pub fn is_creature_type(subtype: &str) -> bool {
    subtype_fits(subtype, &[CardType::Creature])
}

pub fn subtype_fits(subtype: &str, card_types: &[CardType]) -> bool {
    let lower = subtype.to_lowercase();
    let has = |t: CardType| card_types.contains(&t);
    if ARTIFACT_TYPES.contains(&lower.as_str()) {
        has(CardType::Artifact)
    } else if ENCHANTMENT_TYPES.contains(&lower.as_str()) {
        has(CardType::Enchantment)
    } else if LAND_TYPES.contains(&lower.as_str()) {
        has(CardType::Land)
    } else if SPELL_TYPES.contains(&lower.as_str()) {
        has(CardType::Instant) || has(CardType::Sorcery)
    } else if lower == "siege" {
        has(CardType::Battle)
    } else if DUNGEON_TYPES.contains(&lower.as_str()) {
        has(CardType::Dungeon)
    } else {
        has(CardType::Creature) || has(CardType::Planeswalker)
    }
}
