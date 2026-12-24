use crate::cost::Cost;
use crate::effect::Effect;
use crate::target::TargetSpec;
use crate::trigger::Condition;
use serde::{Deserialize, Serialize};

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ModeSelection {
    Exact(usize),
    UpTo(usize),
    AtLeast(usize),
    OneOrBoth,
    OneOrMore,
    AnyNumber,
    /// "Choose up to N {P} worth of modes" (rule 700.2i)
    Pawprints(u32),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ModeChooser {
    #[default]
    Controller,
    Opponent,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Mode {
    pub description: String,
    pub effects: Vec<Effect>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub costs: Vec<Cost>,
    /// Number of pawprint symbols {P} this mode costs (rule 700.2i).
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub pawprints: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct OtherSelection {
    pub condition: Condition,
    pub selection: ModeSelection,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Modes {
    pub selection: ModeSelection,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instead: Option<OtherSelection>,
    #[serde(default)]
    pub allow_repeat: bool,
    #[serde(default)]
    pub chooser: ModeChooser,
    pub modes: Vec<Mode>,
}

impl Mode {
    pub fn targets(&self) -> impl Iterator<Item = &TargetSpec> {
        self.effects.iter().filter_map(Effect::target_spec)
    }
}

impl Modes {
    pub fn targets_of_chosen<'a>(
        &'a self,
        chosen_modes: &[usize],
    ) -> impl Iterator<Item = &'a TargetSpec> {
        chosen_modes
            .iter()
            .filter_map(|&index| self.modes.get(index))
            .flat_map(Mode::targets)
    }

    pub fn min_max(&self) -> (usize, usize) {
        self.min_max_for(false)
    }

    pub fn selection_for(&self, instead: bool) -> ModeSelection {
        match &self.instead {
            Some(other) if instead => other.selection,
            _ => self.selection,
        }
    }

    pub fn min_max_for(&self, instead: bool) -> (usize, usize) {
        let count = self.modes.len();
        match self.selection_for(instead) {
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
