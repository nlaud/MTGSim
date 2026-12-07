//! Extra turns, extra phases and steps, and skipping them (rules 500.7 to 500.12).
//!
//! Nothing can happen between two steps, phases or turns (rule 500.12), so every change of
//! step goes through [`Game::next_step_after`], which settles the added and skipped parts at
//! once and returns the step that really follows.

use crate::game::Game;
use crate::turn::Step;
use mtg_ir::effect::{TurnChange, TurnPart};

/// What a skip removes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipKind {
    Turn,
    Part(TurnPart),
}

/// When an added step or phase begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddedWhen {
    /// Directly after this step ends.
    AfterStep(Step),
    /// Directly after the phase ends.
    AfterPhase(crate::turn::Phase),
}

/// A step or phase that an effect added and that has not begun yet.
#[derive(Clone, Copy, Debug)]
pub struct AddedPart {
    pub when: AddedWhen,
    pub start: Step,
    /// The last step of what was added.
    pub until: Step,
}

/// A detour through added steps: when `until` ends, the turn goes on with `resume`.
#[derive(Clone, Copy, Debug)]
pub struct Detour {
    pub until: Step,
    pub resume: Step,
}

/// The state of the added and skipped turns, phases and steps.
#[derive(Clone, Debug, Default)]
pub struct TurnPlan {
    /// Seats that get an extra turn, the most recently created one last (rule 500.7).
    pub extra_turns: Vec<usize>,
    pub skips: Vec<(usize, SkipKind)>,
    pub added: Vec<AddedPart>,
    pub detours: Vec<Detour>,
    /// An upkeep step has ended this turn (rule 503.2).
    pub upkeep_ended: bool,
    /// The main phases that have begun this turn (rule 505.1b).
    pub main_phases: u32,
}

fn first_step(part: TurnPart) -> Step {
    match part {
        TurnPart::Upkeep => Step::Upkeep,
        TurnPart::Draw => Step::Draw,
        TurnPart::PrecombatMain => Step::PreCombatMain,
        TurnPart::Combat => Step::BeginningOfCombat,
        TurnPart::PostcombatMain => Step::PostCombatMain,
        TurnPart::EndStep => Step::EndStep,
    }
}

/// The part that begins with this step, if any.
fn part_starting_at(step: Step) -> Option<TurnPart> {
    match step {
        Step::Upkeep => Some(TurnPart::Upkeep),
        Step::Draw => Some(TurnPart::Draw),
        Step::PreCombatMain => Some(TurnPart::PrecombatMain),
        Step::BeginningOfCombat => Some(TurnPart::Combat),
        Step::PostCombatMain => Some(TurnPart::PostcombatMain),
        Step::EndStep => Some(TurnPart::EndStep),
        _ => None,
    }
}

fn is_last_of_phase(step: Step) -> bool {
    step.next().is_none_or(|n| n.phase() != step.phase())
}

impl Game {
    /// Whether an upkeep step has ended this turn, or the turn is past its upkeep (rule 503.2).
    pub(crate) fn is_after_upkeep(&self) -> bool {
        self.turn_plan.upkeep_ended || !matches!(self.step, Step::Untap | Step::Upkeep)
    }

    /// Applies an effect that changes the turn structure for `controller` (rules 500.7 to
    /// 500.11). An effect that adds a step or phase to a turn other than its controller's adds
    /// nothing (rule 500.10a).
    pub(crate) fn apply_turn_change(&mut self, controller: usize, change: TurnChange) {
        match change {
            TurnChange::ExtraTurn => self.turn_plan.extra_turns.push(controller),
            TurnChange::SkipNextTurn => self.turn_plan.skips.push((controller, SkipKind::Turn)),
            TurnChange::SkipNext(part) => self
                .turn_plan
                .skips
                .push((controller, SkipKind::Part(part))),
            TurnChange::AdditionalCombat { with_main } => {
                if controller != self.active_player {
                    return;
                }
                let until = if with_main {
                    Step::PostCombatMain
                } else {
                    Step::EndOfCombat
                };
                self.turn_plan.added.push(AddedPart {
                    when: AddedWhen::AfterPhase(self.step.phase()),
                    start: Step::BeginningOfCombat,
                    until,
                });
            }
            TurnChange::AdditionalStepAfterPhase(part) => {
                if controller != self.active_player {
                    return;
                }
                let start = first_step(part);
                self.turn_plan.added.push(AddedPart {
                    when: AddedWhen::AfterPhase(self.step.phase()),
                    start,
                    until: start,
                });
            }
            TurnChange::AdditionalStep(part) => {
                if controller != self.active_player {
                    return;
                }
                let start = first_step(part);
                self.turn_plan.added.push(AddedPart {
                    when: AddedWhen::AfterStep(self.step),
                    start,
                    until: start,
                });
            }
        }
    }

    /// The step that follows `from` in this turn, with the added parts in and the skipped
    /// parts out. `None` when the turn is over.
    pub(crate) fn next_step_after(&mut self, from: Step) -> Option<Step> {
        let phase_ends = is_last_of_phase(from);
        if from == Step::Upkeep {
            self.turn_plan.upkeep_ended = true;
        }
        let queued = self.turn_plan.added.iter().rposition(|a| match a.when {
            AddedWhen::AfterStep(s) => s == from,
            AddedWhen::AfterPhase(p) => phase_ends && p == from.phase(),
        });
        let mut candidate = if let Some(i) = queued {
            let added = self.turn_plan.added.remove(i);
            if let Some(resume) = from.next() {
                self.turn_plan.detours.push(Detour {
                    until: added.until,
                    resume,
                });
            }
            Some(added.start)
        } else if let Some(detour) = self.turn_plan.detours.last().copied()
            && detour.until == from
        {
            self.turn_plan.detours.pop();
            Some(detour.resume)
        } else {
            from.next()
        };
        // Skipped steps and phases are passed as though they did not exist (rule 500.11).
        while let Some(step) = candidate {
            let Some(part) = part_starting_at(step) else {
                break;
            };
            let active = self.active_player;
            let Some(i) = self
                .turn_plan
                .skips
                .iter()
                .position(|(seat, kind)| *seat == active && *kind == SkipKind::Part(part))
            else {
                break;
            };
            self.turn_plan.skips.remove(i);
            candidate = match part {
                TurnPart::Combat => Some(Step::PostCombatMain),
                _ => step.next(),
            };
        }
        candidate
    }

    /// The seat whose turn comes after the one that ends: the player of the most recent extra
    /// turn, or the next player in turn order, passing over skipped turns (rules 500.7, 500.11).
    pub(crate) fn seat_of_next_turn(&mut self, old_active: usize) -> usize {
        self.turn_plan.upkeep_ended = false;
        self.turn_plan.main_phases = 0;
        let mut next = None;
        while let Some(seat) = self.turn_plan.extra_turns.pop() {
            if !self.players[seat].lost {
                next = Some(seat);
                break;
            }
        }
        let mut seat = next.unwrap_or_else(|| self.next_alive(old_active));
        let mut guard = 0;
        while let Some(i) = self
            .turn_plan
            .skips
            .iter()
            .position(|(s, kind)| *s == seat && *kind == SkipKind::Turn)
        {
            self.turn_plan.skips.remove(i);
            seat = self.next_alive(seat);
            guard += 1;
            if guard > 64 {
                break;
            }
        }
        seat
    }
}
