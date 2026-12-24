use crate::ability::Ability;
use crate::card_type::{CardType, SuperType};
use crate::keyword::KeywordId;
use crate::mana::{Color, ManaCost};
use serde::{Deserialize, Serialize};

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub loyalty: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub defense: Option<i32>,
    pub keywords: Vec<KeywordId>,
    pub abilities: Vec<Ability>,
    pub mana_cost: Option<ManaCost>,
    /// What the enchant ability of an Aura allows it to enchant (rule 702.5a).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub enchant: Option<Box<crate::filter::Filter>>,
    /// Canonical key shared by cards with interchangeable names (rule 201.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub interchangeable_key: Option<String>,
    /// The object that the names in these abilities mean, when one object granted an ability
    /// that names it (rule 201.5a). It is an engine group id.
    #[serde(default)]
    #[ts(optional, type = "number")]
    pub granter: Option<u64>,
}
