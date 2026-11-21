use crate::continuous::ContinuousModification;
use crate::cost::Cost;
use crate::effect::Effect;
use crate::filter::Filter;
use crate::keyword::KeywordId;
use crate::replacement::ReplacementEffect;
pub use crate::trigger::{
    AttackTargetFilter, Condition, DamageTargetFilter, EventPattern, PlayerFilter, StepPattern,
    Trigger, TriggerLimit, TriggeredAbility,
};
use serde::{Deserialize, Serialize};

/// Restrictions on when an activated ability can be activated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ActivationRestriction {
    /// "Activate only as a sorcery."
    SorcerySpeed,
    /// "Activate only once each turn."
    OncePerTurn,
}

/// A static ability that continuously modifies the game state (rule 113.3d, 604).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct StaticAbility {
    /// The objects or players this static ability affects.
    pub filter: Filter,
    /// The modifications applied while the ability is active.
    pub modifications: Vec<ContinuousModification>,
    /// Optional condition required for the ability to function (e.g. "as long as it's your turn").
    #[serde(default)]
    pub condition: Option<Condition>,
    /// Optional replacement or prevention effect carried by this static ability (rules 614-616).
    #[serde(default)]
    pub replacement: Option<ReplacementEffect>,
}

/// An ability on an object (rule 113).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Ability {
    /// Spell ability that resolves on the stack (rule 113.3a).
    Spell(Vec<Effect>),
    /// Activated ability with costs and effects (rule 113.3b, 605.1a).
    Activated {
        costs: Vec<Cost>,
        effects: Vec<Effect>,
        is_mana_ability: bool,
        #[serde(default)]
        restrictions: Vec<ActivationRestriction>,
    },
    /// Triggered ability that triggers on an event or phase (rule 113.3c, 603).
    Triggered(TriggeredAbility),
    /// Keyword ability (rule 113.3c).
    Keyword(KeywordId),
    /// Static ability that generates continuous effects (rule 113.3d, 604).
    Static(StaticAbility),
}
