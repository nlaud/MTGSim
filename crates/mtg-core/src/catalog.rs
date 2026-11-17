use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Core card types in Magic.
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

/// Minimal definition of a card needed by the engine.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CardDef {
    pub card_id: String,
    pub name: String,
    pub card_types: Vec<CardType>,
}

impl CardDef {
    pub fn new(
        card_id: impl Into<String>,
        name: impl Into<String>,
        card_types: Vec<CardType>,
    ) -> Self {
        Self {
            card_id: card_id.into(),
            name: name.into(),
            card_types,
        }
    }

    pub fn is_land(&self) -> bool {
        self.card_types.contains(&CardType::Land)
    }

    pub fn is_creature(&self) -> bool {
        self.card_types.contains(&CardType::Creature)
    }
}

/// Definition of a token.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct TokenDef {
    pub name: String,
    pub card_types: Vec<CardType>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
}

impl TokenDef {
    pub fn new(
        name: impl Into<String>,
        card_types: Vec<CardType>,
        power: Option<i32>,
        toughness: Option<i32>,
    ) -> Self {
        Self {
            name: name.into(),
            card_types,
            power,
            toughness,
        }
    }
}

/// Trait for looking up card definitions.
pub trait CardCatalog: Send + Sync {
    fn get(&self, card_id: &str) -> Option<CardDef>;
}

/// In-memory card catalog for tests and synthetic cards.
#[derive(Clone, Default, Debug)]
pub struct SimpleCatalog {
    cards: HashMap<String, CardDef>,
}

impl SimpleCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add(&mut self, def: CardDef) {
        self.cards.insert(def.card_id.clone(), def);
    }
}

impl CardCatalog for SimpleCatalog {
    fn get(&self, card_id: &str) -> Option<CardDef> {
        self.cards.get(card_id).cloned()
    }
}
