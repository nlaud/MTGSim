use crate::ability::Ability;
use crate::card_type::{CardType, SuperType};
use crate::keyword::KeywordId;
use crate::mana::{Color, ManaCost};
use serde::{Deserialize, Serialize};

/// Copiable values of an object (Comprehensive Rules Rule 707.2).
///
/// The copiable values are the values derived from the text printed on the object,
/// as modified by other copy effects, by its face-down status, and by "as enters"
/// abilities that set characteristics. Other effects (such as type-changing,
/// color-changing, ability-granting, counters, and P/T modifications outside copy)
/// are not copiable.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CopiableValues {
    pub name: String,
    pub card_types: Vec<CardType>,
    pub supertypes: Vec<SuperType>,
    pub subtypes: Vec<String>,
    pub colors: Vec<Color>,
    pub power: Option<i32>,
    pub toughness: Option<i32>,
    pub keywords: Vec<KeywordId>,
    pub abilities: Vec<Ability>,
    pub mana_cost: Option<ManaCost>,
}
