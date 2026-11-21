use crate::filter::Filter;
use serde::{Deserialize, Serialize};

/// What kind of object or entity can be targeted (rule 115).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TargetFilter {
    /// Any target (creature or player, rule 115.4).
    AnyTarget,
    /// Target player.
    Player,
    /// Target opponent.
    Opponent,
    /// Target permanent on the battlefield matching filter.
    Permanent(Filter),
    /// Target spell on the stack matching filter.
    Spell(Filter),
    /// Target ability on the stack matching filter.
    Ability(Filter),
    /// Per-opponent target slot: expanded to one slot per opponent at cast time (Rule 115.1c).
    PerOpponent(Box<TargetFilter>),
}

/// A target specification for a spell or ability.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct TargetSpec {
    pub filter: TargetFilter,
    pub count: u32,
}

impl TargetSpec {
    pub fn new(filter: TargetFilter, count: u32) -> Self {
        Self { filter, count }
    }

    pub fn single(filter: TargetFilter) -> Self {
        Self { filter, count: 1 }
    }
}
