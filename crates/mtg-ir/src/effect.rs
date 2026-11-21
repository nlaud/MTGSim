use crate::card_type::CardType;
use crate::filter::Filter;
use crate::keyword::KeywordId;
use crate::mana::Color;
use crate::mana_production::ManaProduction;
use crate::obj_ref::{CounterKind, PlayerRef, Value};
use crate::target::TargetSpec;
use crate::trigger::TriggeredAbility;
use serde::{Deserialize, Serialize};

/// The set of objects affected by an effect (rule 611.2c).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Affected {
    /// Chosen targets.
    Target(TargetSpec),
    /// All objects matching filter with no targeting (locked in on resolution).
    Filtered(Filter),
}

/// An atomic effect performed by a spell or ability (rules 608, 609).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Effect {
    DealDamage {
        target: TargetSpec,
        amount: Value,
    },
    Draw {
        count: Value,
        player: PlayerRef,
    },
    GainLife {
        amount: Value,
        player: PlayerRef,
    },
    LoseLife {
        amount: Value,
        player: PlayerRef,
    },
    Destroy {
        target: Affected,
    },
    Exile {
        target: Affected,
    },
    CreateToken {
        count: Value,
        power: i32,
        toughness: i32,
        colors: Vec<Color>,
        subtypes: Vec<String>,
        /// Card types of the token. Empty means a plain creature token.
        #[serde(default)]
        card_types: Vec<CardType>,
        /// Keywords the token has.
        #[serde(default)]
        keywords: Vec<KeywordId>,
        player: PlayerRef,
    },
    PutCounters {
        target: TargetSpec,
        counter: CounterKind,
        count: Value,
    },
    CounterSpell {
        target: TargetSpec,
    },
    Tap {
        target: Affected,
    },
    Untap {
        target: Affected,
    },
    ContinuousMod {
        affected: Affected,
        power_mod: i32,
        toughness_mod: i32,
        keywords: Vec<KeywordId>,
    },
    AddMana {
        player: PlayerRef,
        mana: ManaProduction,
    },
    CreateDelayedTrigger {
        ability: Box<TriggeredAbility>,
        one_shot: bool,
        until_end_of_turn: bool,
    },
    GrantTrigger {
        target: Affected,
        ability: Box<TriggeredAbility>,
        until_end_of_turn: bool,
    },
    ReflexiveTrigger {
        ability: Box<TriggeredAbility>,
    },
}

impl Effect {
    pub fn target_spec(&self) -> Option<&TargetSpec> {
        match self {
            Self::DealDamage { target, .. }
            | Self::PutCounters { target, .. }
            | Self::CounterSpell { target } => Some(target),
            Self::Destroy {
                target: Affected::Target(target),
            }
            | Self::Exile {
                target: Affected::Target(target),
            }
            | Self::Tap {
                target: Affected::Target(target),
            }
            | Self::Untap {
                target: Affected::Target(target),
            }
            | Self::ContinuousMod {
                affected: Affected::Target(target),
                ..
            }
            | Self::GrantTrigger {
                target: Affected::Target(target),
                ..
            } => Some(target),
            _ => None,
        }
    }
}
