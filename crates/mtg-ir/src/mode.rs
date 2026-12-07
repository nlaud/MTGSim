//! Modal spells and abilities representation (Rule 700.2).

use crate::cost::Cost;
use crate::effect::Effect;
use crate::target::TargetSpec;
use serde::{Deserialize, Serialize};

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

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
    /// "Choose any number"
    AnyNumber,
    /// "Choose up to N {P} worth of modes" (rule 700.2i)
    Pawprints(u32),
}

/// Which player chooses the modes for a modal spell or ability (rule 700.2e).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ModeChooser {
    #[default]
    Controller,
    Opponent,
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
    /// Additional cost required when this mode is chosen (rule 700.2h).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub costs: Vec<Cost>,
    /// Number of pawprint symbols {P} this mode costs (rule 700.2i).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub pawprints: u32,
}

/// Modal configuration for an ability or spell.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Modes {
    pub selection: ModeSelection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kicked_selection: Option<ModeSelection>,
    /// Whether the same mode may be chosen more than once (rule 700.2d).
    #[serde(default)]
    pub allow_repeat: bool,
    /// Who chooses the modes (rule 700.2e).
    #[serde(default)]
    pub chooser: ModeChooser,
    pub modes: Vec<Mode>,
}

impl Modes {
    /// The fewest and most modes to choose (rule 700.2).
    pub fn min_max(&self) -> (usize, usize) {
        self.min_max_for(false)
    }

    /// The fewest and most modes to choose; a kicked spell uses its own selection when it has
    /// one ("If this spell was kicked, choose any number instead").
    pub fn min_max_for(&self, kicked: bool) -> (usize, usize) {
        let selection = match (kicked, self.kicked_selection) {
            (true, Some(k)) => k,
            _ => self.selection,
        };
        let count = self.modes.len();
        match selection {
            ModeSelection::Exact(n) => (n, n),
            ModeSelection::UpTo(n) => (0, if self.allow_repeat { n } else { n.min(count) }),
            ModeSelection::AtLeast(n) => (n, count),
            ModeSelection::OneOrBoth => (1, 2.min(count)),
            ModeSelection::OneOrMore => (1, count),
            ModeSelection::AnyNumber => (0, count),
            ModeSelection::Pawprints(budget) => (0, budget as usize),
        }
    }
}
