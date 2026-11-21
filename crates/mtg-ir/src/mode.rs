//! Modal spells and abilities representation (Rule 700.2).

use crate::effect::Effect;
use crate::target::TargetSpec;
use serde::{Deserialize, Serialize};

/// Mode selection constraints (rule 700.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ModeSelection {
    /// "Choose one" -> Exact(1), "Choose two" -> Exact(2)
    Exact(usize),
    /// "Choose up to N"
    UpTo(usize),
    /// "Choose at least N"
    AtLeast(usize),
    /// "Choose one or both"
    OneOrBoth,
    /// "Choose one or more"
    OneOrMore,
}

/// A single mode in a modal spell or ability.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Mode {
    pub description: String,
    pub effects: Vec<Effect>,
    #[serde(default)]
    pub targets: Vec<TargetSpec>,
}

/// Modal configuration for an ability or spell.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Modes {
    pub selection: ModeSelection,
    pub modes: Vec<Mode>,
}

impl Modes {
    pub fn min_max(&self) -> (usize, usize) {
        match self.selection {
            ModeSelection::Exact(n) => (n, n),
            ModeSelection::UpTo(n) => (0, n),
            ModeSelection::AtLeast(n) => (n, self.modes.len()),
            ModeSelection::OneOrBoth => (1, 2.min(self.modes.len())),
            ModeSelection::OneOrMore => (1, self.modes.len()),
        }
    }
}
