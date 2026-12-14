use crate::game::Game;
use crate::turn::{Phase, Step};
use mtg_ir::ability::{CombatPoint, CombatTiming};

const ATTACKERS: u8 = 1;
const BLOCKERS: u8 = 2;
const DAMAGE: u8 = 4;
const END_OF_COMBAT: u8 = 8;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CombatProgress {
    pub combats: u32,
    first: u8,
    current: u8,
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
    pub(crate) fn note_combat_progress(&mut self) {
        self.combat_progress = self.combat_progress_now();
    }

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
            progress.combats = 1;
        }
        progress.current |= bit;
        progress.ever |= bit;
        if progress.combats == 1 {
            progress.first |= bit;
        }
        progress
    }

    pub(crate) fn combat_timing_allows(&self, timing: &CombatTiming) -> bool {
        let progress = &self.combat_progress_now();
        let in_combat = self.phase == Phase::Combat;
        if timing.only_during_combat && !in_combat {
            return false;
        }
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
                if progress.combats == 0
                    && !matches!(self.phase, Phase::Beginning | Phase::PreCombatMain)
                {
                    return false;
                }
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
