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

/// A point in the combat phase that a spell or ability may be restricted to (rule 506.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum CombatPoint {
    /// The turn-based action of declaring attackers: the declare attackers step begins.
    AttackersDeclared,
    /// The turn-based action of declaring blockers: the declare blockers step begins.
    BlockersDeclared,
    /// The combat damage step begins.
    CombatDamage,
    /// The end of combat step begins.
    EndOfCombat,
    /// The combat phase begins.
    CombatPhase,
}

/// "Cast this spell only [during combat] [before / after <point>]" (rule 506.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CombatTiming {
    /// "during combat" or "during a certain player's combat phase" (rule 506.8c).
    pub only_during_combat: bool,
    pub before: Option<CombatPoint>,
    pub after: Option<CombatPoint>,
}

/// Restrictions on when an activated ability can be activated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ActivationRestriction {
    /// "Activate only as a sorcery."
    SorcerySpeed,
    /// "Activate only once each turn."
    OncePerTurn,
    /// "Activate only during combat before blockers are declared" and the like (rule 506.8g).
    CombatTiming(CombatTiming),
    /// "Activate only as an instant": the timing of an instant spell (rule 602.5e), which is any
    /// time its controller has priority.
    AsInstant,
    /// "Activate only if this Class is level N" (rule 717.2a).
    ClassLevelIs(u32),
    /// An ability that comes with a Class level: it works only at that level or above.
    ClassLevelAtLeast(u32),
    /// "Activate only if this Case is solved" (rule 702.169d).
    Solved,
    /// A station striation: the permanent needs this many charge counters (rule 722.2a).
    ChargeAtLeast(u32),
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
    /// Ward (rule 702.21): whenever this becomes the target of a spell or ability an opponent
    /// controls, counter it unless that player pays the cost.
    Ward(Vec<Cost>),
    /// Static ability that generates continuous effects (rule 113.3d, 604).
    Static(StaticAbility),
    /// "Cast this spell only after your upkeep step" and its opponent's-turn form (rule 503.2).
    CastOnlyAfterUpkeep { opponents_turn: bool },
    /// "Cast this spell only before attackers are declared" and the like (rule 506.8).
    CastOnlyAtCombatTiming(CombatTiming),
}

impl Ability {
    pub fn effects(&self) -> &[Effect] {
        match self {
            Self::Spell(effs) => effs.as_slice(),
            Self::Activated { effects, .. } => effects.as_slice(),
            Self::Triggered(ta) => ta.effects.as_slice(),
            _ => &[],
        }
    }

    pub fn modal_modes(&self) -> Option<&crate::mode::Modes> {
        for eff in self.effects() {
            if let Effect::Modal(modes) = eff {
                return Some(modes);
            }
        }
        None
    }

    pub fn targets_for_modes(&self, chosen_modes: &[usize]) -> Vec<crate::target::TargetSpec> {
        let mut targets = Vec::new();
        for eff in self.effects() {
            match eff {
                Effect::Modal(modes) => {
                    for &idx in chosen_modes {
                        if let Some(mode) = modes.modes.get(idx) {
                            targets.extend(mode.targets.iter().cloned());
                            for mode_eff in &mode.effects {
                                // A parsed mode lists the targets of its effects in `targets`
                                // too, and a target is asked for once.
                                if let Some(spec) = mode_eff.target_spec()
                                    && !mode.targets.contains(spec)
                                {
                                    targets.push(spec.clone());
                                }
                            }
                        }
                    }
                }
                other => {
                    if let Some(spec) = other.target_spec() {
                        targets.push(spec.clone());
                    }
                }
            }
        }
        targets
    }

    pub fn has_x(&self) -> bool {
        match self {
            Self::Activated { costs, effects, .. } => {
                costs.iter().any(|c| match c {
                    Cost::Mana(mc) => mc.x > 0,
                    _ => false,
                }) || effects.iter().any(|e| e.references_x())
            }
            Self::Spell(effs) => effs.iter().any(|e| e.references_x()),
            Self::Triggered(ta) => ta.effects.iter().any(|e| e.references_x()),
            _ => false,
        }
    }
}
