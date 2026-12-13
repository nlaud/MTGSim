use crate::filter::Filter;
use crate::mana::{ManaColor, ManaCost};
use crate::obj_ref::Value;
use crate::replacement::ChosenValue;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ChoiceMode {
    /// Each mana can be chosen independently, in any combination of allowed options.
    AnyCombination,
    /// All mana produced must be of the same chosen color/symbol.
    Same,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ManaProduction {
    Fixed(ManaCost),
    /// Mana of the color the source chose as it entered (rule 607.2d). It makes no mana when
    /// no color was chosen (rule 607.5a).
    ChosenColor {
        amount: Value,
    },
    /// General production: an amount, the symbols the player may choose from, and whether each
    /// mana is chosen on its own or all must match.
    Flexible {
        amount: Value,
        options: BTreeSet<ManaColor>,
        mode: ChoiceMode,
    },
    CommanderColorIdentity {
        amount: Value,
        mode: ChoiceMode,
    },
    /// One mana of a type that the permanents matching the filter "could produce" (rules 106.5
    /// and 106.7). With `any_type` the type may be colorless, else only a color.
    CouldProduce {
        filter: Filter,
        any_type: bool,
    },
    /// One mana of either of the colors the player circled for this card when building the
    /// deck (rule 207.5).
    Circled,
}

impl ManaProduction {
    pub fn flexible(
        amount: Value,
        options: impl IntoIterator<Item = ManaColor>,
        mode: ChoiceMode,
    ) -> Self {
        Self::Flexible {
            amount,
            options: options.into_iter().collect(),
            mode,
        }
    }

    pub fn any_combination(amount: Value, options: impl IntoIterator<Item = ManaColor>) -> Self {
        Self::flexible(amount, options, ChoiceMode::AnyCombination)
    }

    pub fn same_color(amount: Value, options: impl IntoIterator<Item = ManaColor>) -> Self {
        Self::flexible(amount, options, ChoiceMode::Same)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ManaRestriction {
    /// "Spend this mana only to cast spells that match the filter."
    CastSpells { filter: Filter },
    /// "This mana can't be spent to cast spells that match the filter" (it may pay for anything else).
    NotCastSpells { filter: Filter },
}

impl ManaRestriction {
    pub fn with_chosen(&self, chosen: Option<&ChosenValue>) -> Self {
        match self {
            Self::CastSpells { filter } => Self::CastSpells {
                filter: filter.with_chosen(chosen),
            },
            Self::NotCastSpells { filter } => Self::NotCastSpells {
                filter: filter.with_chosen(chosen),
            },
        }
    }
}
