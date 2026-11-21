use crate::filter::Filter;
use crate::obj_ref::{CounterKind, Value};
use crate::trigger::{Condition, DamageTargetFilter, PlayerFilter, StepPattern};
use crate::zone::ZoneKind;
use serde::{Deserialize, Serialize};

/// What kind of choice is made as a permanent enters the battlefield (rule 614.1c).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum AsEntersChoice {
    Color,
    Opponent,
    CardType,
}

/// What happens instead of drawing a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DrawReplacementAction {
    Skip,
    ExileTopCard,
}

/// Modification or prevention applied to damage (rules 614, 615).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DamageModification {
    Double,
    PreventAll,
    PreventNext(Value),
    Add(Value),
}

/// Modification applied to life gain.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum LifeGainModification {
    Add(Value),
    Double,
}

/// Category of replacement or prevention effect (rules 614-616).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ReplacementKind {
    /// Permanent enters tapped (self or other matching filter)
    EntersTapped { filter: Option<Filter> },
    /// Permanent enters with counters (self or other matching filter)
    EntersWithCounters {
        filter: Option<Filter>,
        counter: CounterKind,
        count: Value,
    },
    /// "As ~ enters, choose ..."
    AsEntersChoose { choice: AsEntersChoice },
    /// "You may have ~ enter the battlefield as a copy of [filter] [with exceptions]"
    EntersAsCopy {
        filter: Option<Filter>,
        #[serde(default)]
        exceptions: Vec<crate::continuous::ContinuousModification>,
    },
    /// Zone change replacement (e.g. "If this would die, exile instead", "If a card would be put into a graveyard from anywhere, exile instead")
    ZoneChange {
        filter: Option<Filter>,
        from: Option<ZoneKind>,
        to: ZoneKind,
        replacement_to: ZoneKind,
    },
    /// Draw replacement (e.g. skip draw, or exile top card instead)
    Draw {
        player: PlayerFilter,
        step: Option<StepPattern>,
        action: DrawReplacementAction,
    },
    /// Damage replacement / modification / prevention (e.g. double damage, prevent all combat damage, prevent next N damage)
    Damage {
        source_filter: Option<Filter>,
        target_filter: Option<DamageTargetFilter>,
        is_combat: Option<bool>,
        modification: DamageModification,
    },
    /// "Damage can't be prevented" (rule 615.12)
    DamageCantBePrevented,
    /// Token creation replacement (e.g. "twice that many tokens instead")
    TokenCreation {
        player: PlayerFilter,
        multiplier: u32,
    },
    /// Life gain replacement (e.g. "gain that much plus 1 instead")
    LifeGain {
        player: PlayerFilter,
        modification: LifeGainModification,
    },
}

/// A replacement or prevention effect (rules 614-616).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ReplacementEffect {
    /// Rule 614.15: whether this is a self-replacement effect (always applied first).
    pub is_self: bool,
    /// Optional condition required for the replacement to apply.
    #[serde(default)]
    pub condition: Option<Condition>,
    /// The specific replacement effect kind.
    pub kind: ReplacementKind,
}
