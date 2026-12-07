use crate::mana::{ManaColor, ManaCost};
use crate::obj_ref::Value;
use serde::{Deserialize, Serialize};

/// Mode for choosing multiple mana colors or symbols.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ChoiceMode {
    /// Each mana can be chosen independently, in any combination of allowed options.
    AnyCombination,
    /// All mana produced must be of the same chosen color/symbol.
    Same,
}

/// Specification of mana produced by an effect (rules 106, 605).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ManaProduction {
    /// Fixed concrete symbols, e.g. {B}{B}{B} or {G}.
    Fixed(ManaCost),
    /// Mana of the color the source chose as it entered (rule 607.2d). It makes no mana when
    /// no color was chosen (rule 607.5a).
    ChosenColor { amount: Value },
    /// General production: an amount, the symbols the player may choose from, and whether each
    /// mana is chosen on its own or all must match.
    /// Build it with [`ManaProduction::flexible`], which keeps `options` sorted and unique.
    Flexible {
        amount: Value,
        options: Vec<ManaColor>,
        mode: ChoiceMode,
    },
    /// Mana of any color in the controller's commander's color identity (rule 903.4).
    CommanderColorIdentity { amount: Value, mode: ChoiceMode },
}

impl ManaProduction {
    /// General production with the options in canonical order, so that "{G} or {B}" and
    /// "{B} or {G}" give equal values.
    pub fn flexible(amount: Value, mut options: Vec<ManaColor>, mode: ChoiceMode) -> Self {
        options.sort();
        options.dedup();
        Self::Flexible {
            amount,
            options,
            mode,
        }
    }

    /// Each mana is chosen on its own from the options.
    pub fn any_combination(amount: Value, options: Vec<ManaColor>) -> Self {
        Self::flexible(amount, options, ChoiceMode::AnyCombination)
    }

    /// All the mana is one color chosen from the options.
    pub fn same_color(amount: Value, options: Vec<ManaColor>) -> Self {
        Self::flexible(amount, options, ChoiceMode::Same)
    }
}
