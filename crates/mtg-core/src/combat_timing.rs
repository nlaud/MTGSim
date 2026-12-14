use crate::game::Game;
use crate::turn::{Phase, Step};
use mtg_ir::ability::{CombatPoint, CombatTiming};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct CombatSteps(u8);

impl CombatSteps {
    const NONE: Self = Self(0);
    const ATTACKERS: Self = Self(1);
    const BLOCKERS: Self = Self(2);
    const DAMAGE: Self = Self(4);
    const END_OF_COMBAT: Self = Self(8);

    fn of(point: CombatPoint) -> Self {
        match point {
            CombatPoint::AttackersDeclared => Self::ATTACKERS,
            CombatPoint::BlockersDeclared => Self::BLOCKERS,
            CombatPoint::CombatDamage => Self::DAMAGE,
            CombatPoint::EndOfCombat => Self::END_OF_COMBAT,
            CombatPoint::CombatPhase => Self::NONE,
        }
    }

    fn reached_by(step: Step) -> Self {
        match step {
            Step::DeclareAttackers => Self::ATTACKERS,
            Step::DeclareBlockers => Self::ATTACKERS.and(Self::BLOCKERS),
            Step::FirstStrikeCombatDamage | Step::CombatDamage => {
                Self::ATTACKERS.and(Self::BLOCKERS).and(Self::DAMAGE)
            }
            Step::EndOfCombat => Self::END_OF_COMBAT,
            _ => Self::NONE,
        }
    }

    const fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    fn add(&mut self, other: Self) {
        *self = self.and(other);
    }

    fn has(self, other: Self) -> bool {
        other.0 != 0 && self.0 & other.0 == other.0
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CombatProgress {
    pub combats: u32,
    first_combat_steps: CombatSteps,
    this_combat_steps: CombatSteps,
    steps_this_turn: CombatSteps,
    last_step: Option<Step>,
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
        if self.step == Step::BeginningOfCombat {
            progress.combats += 1;
            progress.this_combat_steps = CombatSteps::NONE;
        }
        let reached = CombatSteps::reached_by(self.step);
        if self.phase == Phase::Combat && progress.combats == 0 {
            progress.combats = 1;
        }
        progress.this_combat_steps.add(reached);
        progress.steps_this_turn.add(reached);
        if progress.combats == 1 {
            progress.first_combat_steps.add(reached);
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
            progress.this_combat_steps
        } else {
            progress.first_combat_steps
        };
        if let Some(point) = timing.before {
            if point == CombatPoint::CombatPhase {
                if progress.combats > 0
                    || !matches!(self.phase, Phase::Beginning | Phase::PreCombatMain)
                {
                    return false;
                }
            } else {
                if window.has(CombatSteps::of(point)) {
                    return false;
                }
                if progress.combats == 0
                    && !matches!(self.phase, Phase::Beginning | Phase::PreCombatMain)
                {
                    return false;
                }
                let skipped = progress.combats > 0
                    && window.has(CombatSteps::ATTACKERS)
                    && (window.has(CombatSteps::END_OF_COMBAT)
                        || matches!(self.phase, Phase::PostCombatMain | Phase::Ending))
                    && !window.has(CombatSteps::BLOCKERS)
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
                progress.this_combat_steps
            } else {
                progress.steps_this_turn
            };
            match point {
                CombatPoint::CombatPhase => {
                    if progress.combats == 0 || (in_combat && !timing.only_during_combat) {
                        return false;
                    }
                }
                other => {
                    if !seen.has(CombatSteps::of(other)) {
                        return false;
                    }
                }
            }
        }
        true
    }
}
