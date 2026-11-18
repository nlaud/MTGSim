use serde::{Deserialize, Serialize};

/// Main phases of a turn (rules 500-514).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Phase {
    Beginning,
    PreCombatMain,
    Combat,
    PostCombatMain,
    Ending,
}

/// Individual steps and phases within a turn (rules 501-514).
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum Step {
    Untap,
    Upkeep,
    Draw,
    PreCombatMain,
    BeginningOfCombat,
    DeclareAttackers,
    DeclareBlockers,
    FirstStrikeCombatDamage,
    CombatDamage,
    EndOfCombat,
    PostCombatMain,
    EndStep,
    Cleanup,
}

impl Step {
    /// Returns true if players receive priority during this step under normal conditions.
    pub fn receives_priority(&self) -> bool {
        match self {
            Step::Untap => false,
            Step::Upkeep
            | Step::Draw
            | Step::PreCombatMain
            | Step::BeginningOfCombat
            | Step::DeclareAttackers
            | Step::DeclareBlockers
            | Step::FirstStrikeCombatDamage
            | Step::CombatDamage
            | Step::EndOfCombat
            | Step::PostCombatMain
            | Step::EndStep => true,
            Step::Cleanup => false,
        }
    }

    /// The phase to which this step belongs.
    pub fn phase(&self) -> Phase {
        match self {
            Step::Untap | Step::Upkeep | Step::Draw => Phase::Beginning,
            Step::PreCombatMain => Phase::PreCombatMain,
            Step::BeginningOfCombat
            | Step::DeclareAttackers
            | Step::DeclareBlockers
            | Step::FirstStrikeCombatDamage
            | Step::CombatDamage
            | Step::EndOfCombat => Phase::Combat,
            Step::PostCombatMain => Phase::PostCombatMain,
            Step::EndStep | Step::Cleanup => Phase::Ending,
        }
    }

    /// The step that follows this one in turn sequence.
    pub fn next(&self) -> Option<Step> {
        match self {
            Step::Untap => Some(Step::Upkeep),
            Step::Upkeep => Some(Step::Draw),
            Step::Draw => Some(Step::PreCombatMain),
            Step::PreCombatMain => Some(Step::BeginningOfCombat),
            Step::BeginningOfCombat => Some(Step::DeclareAttackers),
            Step::DeclareAttackers => Some(Step::DeclareBlockers),
            Step::DeclareBlockers => Some(Step::CombatDamage), // or FirstStrikeDamage if applicable
            Step::FirstStrikeCombatDamage => Some(Step::CombatDamage),
            Step::CombatDamage => Some(Step::EndOfCombat),
            Step::EndOfCombat => Some(Step::PostCombatMain),
            Step::PostCombatMain => Some(Step::EndStep),
            Step::EndStep => Some(Step::Cleanup),
            Step::Cleanup => None, // Signals end of turn
        }
    }
}
