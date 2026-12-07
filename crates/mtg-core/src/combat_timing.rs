//! Spells and abilities that can be cast or activated only at a point of the combat phase
//! (rule 506.8).

use crate::game::Game;
use crate::turn::{Phase, Step};
use mtg_ir::ability::{CombatPoint, CombatTiming};

const ATTACKERS: u8 = 1;
const BLOCKERS: u8 = 2;
const DAMAGE: u8 = 4;
const END_OF_COMBAT: u8 = 8;

/// Which steps of the combat phases of the turn have begun.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CombatProgress {
    /// How many combat phases have begun this turn.
    pub combats: u32,
    /// The steps that have begun in the first combat phase.
    first: u8,
    /// The steps that have begun in the current or latest combat phase.
    current: u8,
    /// The steps that have begun in any combat phase this turn.
    ever: u8,
    last_step: Option<Step>,
}

fn bit_of(point: CombatPoint) -> u8 {
    match point {
        CombatPoint::AttackersDeclared => ATTACKERS,
        CombatPoint::BlockersDeclared => BLOCKERS,
        CombatPoint::CombatDamage => DAMAGE,
        CombatPoint::EndOfCombat => END_OF_COMBAT,
        CombatPoint::CombatPhase => 0,
    }
}

impl Game {
    /// Records the step the game is in, so that "only before blockers are declared" and its
    /// kin know what has begun (rule 506.8).
    pub(crate) fn note_combat_progress(&mut self) {
        self.combat_progress = self.combat_progress_now();
    }

    /// What has begun this turn, counting the step the game is in now.
    fn combat_progress_now(&self) -> CombatProgress {
        let mut progress = self.combat_progress.clone();
        if progress.last_step == Some(self.step) {
            return progress;
        }
        progress.last_step = Some(self.step);
        let bit = match self.step {
            Step::BeginningOfCombat => {
                progress.combats += 1;
                progress.current = 0;
                0
            }
            Step::DeclareAttackers => ATTACKERS,
            Step::DeclareBlockers => ATTACKERS | BLOCKERS,
            Step::FirstStrikeCombatDamage | Step::CombatDamage => ATTACKERS | BLOCKERS | DAMAGE,
            Step::EndOfCombat => END_OF_COMBAT,
            _ => 0,
        };
        if self.phase == Phase::Combat && progress.combats == 0 {
            // A game set up in the middle of combat has begun that combat phase.
            progress.combats = 1;
        }
        progress.current |= bit;
        progress.ever |= bit;
        if progress.combats == 1 {
            progress.first |= bit;
        }
        progress
    }

    /// Whether a spell or ability that carries this timing may be cast or activated now
    /// (rules 506.8a to 506.8f).
    pub(crate) fn combat_timing_allows(&self, timing: &CombatTiming) -> bool {
        let progress = &self.combat_progress_now();
        let in_combat = self.phase == Phase::Combat;
        if timing.only_during_combat && !in_combat {
            return false;
        }
        // Without "during combat", a "before" restriction looks at the first combat phase only
        // (rule 506.8d).
        let window = if timing.only_during_combat {
            progress.current
        } else {
            progress.first
        };
        if let Some(point) = timing.before {
            if point == CombatPoint::CombatPhase {
                if progress.combats > 0
                    || !matches!(self.phase, Phase::Beginning | Phase::PreCombatMain)
                {
                    return false;
                }
            } else {
                let bit = bit_of(point);
                if window & bit != 0 {
                    return false;
                }
                // The combat phase was skipped: only before the precombat main phase ends.
                if progress.combats == 0
                    && !matches!(self.phase, Phase::Beginning | Phase::PreCombatMain)
                {
                    return false;
                }
                // The declare blockers and combat damage steps were skipped (rule 508.8):
                // only before the declare attackers step ends.
                let skipped = progress.combats > 0
                    && window & ATTACKERS != 0
                    && (window & END_OF_COMBAT != 0
                        || matches!(self.phase, Phase::PostCombatMain | Phase::Ending))
                    && window & BLOCKERS == 0
                    && matches!(
                        point,
                        CombatPoint::BlockersDeclared | CombatPoint::CombatDamage
                    );
                if skipped {
                    return false;
                }
            }
        }
        if let Some(point) = timing.after {
            let seen = if timing.only_during_combat {
                progress.current
            } else {
                progress.ever
            };
            match point {
                CombatPoint::CombatPhase => {
                    if progress.combats == 0 || (in_combat && !timing.only_during_combat) {
                        return false;
                    }
                }
                other => {
                    if seen & bit_of(other) == 0 {
                        return false;
                    }
                }
            }
        }
        true
    }
}
