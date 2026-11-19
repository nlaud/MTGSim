//! Registry for card types, supertypes, and batches.

use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::filter::SubtypeBatchKind;

pub fn parse_card_type(word: &str) -> Option<CardType> {
    match word {
        "artifact" | "artifacts" => Some(CardType::Artifact),
        "creature" | "creatures" => Some(CardType::Creature),
        "enchantment" | "enchantments" => Some(CardType::Enchantment),
        "instant" | "instants" => Some(CardType::Instant),
        "land" | "lands" => Some(CardType::Land),
        "planeswalker" | "planeswalkers" => Some(CardType::Planeswalker),
        "sorcery" | "sorceries" => Some(CardType::Sorcery),
        "battle" | "battles" => Some(CardType::Battle),
        _ => None,
    }
}

pub fn parse_supertype(word: &str) -> Option<SuperType> {
    match word {
        "basic" => Some(SuperType::Basic),
        "legendary" => Some(SuperType::Legendary),
        "snow" => Some(SuperType::Snow),
        "world" => Some(SuperType::World),
        _ => None,
    }
}

pub fn parse_batch(word: &str) -> Option<SubtypeBatchKind> {
    match word {
        "outlaw" | "outlaws" => Some(SubtypeBatchKind::Outlaw),
        _ => None,
    }
}
