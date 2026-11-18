use crate::mana::{ManaColor, ManaCost};
use crate::obj_ref::Value;
use serde::{Deserialize, Serialize};

/// Specification of mana produced by an effect (rules 106, 605).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ManaProduction {
    /// Fixed concrete symbols, e.g. {B}{B}{B} or {G}.
    Fixed(ManaCost),
    /// Mana of any color, where each mana is chosen individually.
    AnyColor { amount: Value },
    /// Mana of any one color (all mana produced must be the same color).
    AnyOneColor { amount: Value },
    /// A choice between specific color options (e.g. {R} or {G}), with an amount.
    Choice {
        options: Vec<ManaColor>,
        amount: Value,
    },
}
