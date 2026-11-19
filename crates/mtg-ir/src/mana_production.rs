use crate::mana::{ManaColor, ManaCost};
use crate::obj_ref::Value;
use serde::{Deserialize, Serialize};

/// Mode for choosing multiple mana colors or symbols.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ChoiceMode {
    /// Each mana can be chosen independently, in any combination of allowed options.
    AnyCombination,
    /// All mana produced must be of the same chosen color/symbol.
    Same,
}

/// Specification of mana produced by an effect (rules 106, 605).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ManaProduction {
    /// Fixed concrete symbols, e.g. {B}{B}{B} or {G}.
    Fixed(ManaCost),
    /// General production: an amount, the symbols the player may choose from (empty means any
    /// of the five colors), and whether each mana is chosen on its own or all must match.
    Flexible {
        amount: Value,
        options: Vec<ManaColor>,
        mode: ChoiceMode,
    },
}

impl ManaProduction {
    /// Convenience constructor for any combination of colors.
    pub fn any_combination(amount: Value, options: Vec<ManaColor>) -> Self {
        Self::Flexible {
            amount,
            options,
            mode: ChoiceMode::AnyCombination,
        }
    }

    /// Convenience constructor for mana of any one color.
    pub fn same_color(amount: Value, options: Vec<ManaColor>) -> Self {
        Self::Flexible {
            amount,
            options,
            mode: ChoiceMode::Same,
        }
    }

    /// The colors a player may choose from, with an empty list meaning any of the five colors.
    pub fn choosable(options: &[ManaColor]) -> Vec<ManaColor> {
        if options.is_empty() {
            vec![
                ManaColor::White,
                ManaColor::Blue,
                ManaColor::Black,
                ManaColor::Red,
                ManaColor::Green,
            ]
        } else {
            options.to_vec()
        }
    }
}
