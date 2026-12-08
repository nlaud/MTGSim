//! Extra turns, extra phases and steps, and skipping them (rules 500.7 to 500.12).
//!
//! Nothing can happen between two steps, phases or turns (rule 500.12), so every change of
//! step goes through [`Game::next_step_after`], which settles the added and skipped parts at
//! once and returns the step that really follows.

use crate::decision::{Decision, DecisionRequest};
use crate::game::Game;
use crate::object::{GroupId, ObjectState};
use crate::turn::Step;
use mtg_ir::Ability;
use mtg_ir::effect::{Effect, TurnChange, TurnPart};
use mtg_ir::replacement::ReplacementKind;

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

/// A player is being asked whether to skip the step that would begin now (rule 614.10b).
#[derive(Clone, Debug)]
pub struct SkipOffer {
    pub source: GroupId,
    pub part: TurnPart,
    /// What the player does after skipping it.
    pub then: Vec<Effect>,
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
    /// The skip a player is deciding about.
    pub offer: Option<SkipOffer>,
    /// What is done as the first thing of the next step that happens (rule 614.10b).
    pub after_skip: Vec<SkipOffer>,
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
            // A step that a permanent skips anyway uses up no skip that waits for the next
            // one that happens (rule 614.10a).
            if self.static_skip(part, false).is_none() {
                let Some(i) = self
                    .turn_plan
                    .skips
                    .iter()
                    .position(|(seat, kind)| *seat == active && *kind == SkipKind::Part(part))
                else {
                    break;
                };
                self.turn_plan.skips.remove(i);
            }
            candidate = match part {
                TurnPart::Combat => Some(Step::PostCombatMain),
                _ => step.next(),
            };
        }
        candidate
    }

    /// A permanent that skips this part of the active player's turn (rule 614.1b), with what
    /// the player does after an optional skip.
    fn static_skip(&self, part: TurnPart, optional: bool) -> Option<(GroupId, Vec<Effect>)> {
        let active = self.active_player;
        crate::replacement::collect_active_replacement_effects(self, None)
            .into_iter()
            .find_map(|record| match record.effect.kind {
                ReplacementKind::SkipPart {
                    player,
                    part: skipped,
                    optional: may,
                    then,
                } if skipped == part
                    && may == optional
                    && crate::replacement::player_filter_matches(
                        record.controller,
                        &player,
                        active,
                    ) =>
                {
                    Some((record.source, then))
                }
                _ => None,
            })
    }

    /// Asks the active player about a step or phase it may skip, before it would begin. A part
    /// that is skipped anyway is not offered.
    pub(crate) fn offer_step_skip(&mut self) -> Option<DecisionRequest> {
        let part = part_starting_at(self.step.next()?)?;
        let active = self.active_player;
        let skipped = self.static_skip(part, false).is_some()
            || self
                .turn_plan
                .skips
                .contains(&(active, SkipKind::Part(part)));
        if skipped {
            return None;
        }
        let (source, then) = self.static_skip(part, true)?;
        let state = self.battlefield.find(source)?.state.clone();
        self.turn_plan.offer = Some(SkipOffer { source, part, then });
        Some(DecisionRequest::ChooseOptional {
            seat: active,
            ability: source,
            source_name: self.permanent_name(&state),
            text: self.skip_text(&state),
            skips_step: true,
        })
    }

    /// The line of rules text that offers the skip.
    fn skip_text(&self, state: &ObjectState) -> String {
        self.get_card_def(&state.kind)
            .and_then(|def| {
                let face = def.active_face(state);
                face.abilities
                    .iter()
                    .zip(&face.ability_texts)
                    .find(|(ability, _)| {
                        matches!(ability, Ability::Static(sa) if sa.replacement.as_ref().is_some_and(
                            |r| matches!(r.kind, ReplacementKind::SkipPart { .. })
                        ))
                    })
                    .map(|(_, text)| text.clone())
            })
            .unwrap_or_default()
    }

    /// Carries out the answer to a skip offer, and ends the step.
    pub(crate) fn answer_step_skip(&mut self, accept: bool) -> bool {
        let Some(offer) = self.turn_plan.offer.take() else {
            return false;
        };
        self.pending_request = None;
        self.decision_log.push(Decision::ChooseOptional { accept });
        if accept {
            let active = self.active_player;
            self.turn_plan
                .skips
                .push((active, SkipKind::Part(offer.part)));
            self.turn_plan.after_skip.push(offer);
        }
        self.go_to_next_step();
        true
    }

    /// Ends the current step and begins the one that follows.
    pub(crate) fn go_to_next_step(&mut self) {
        let from = self.step;
        let Some(next_step) = self.next_step_after(from) else {
            self.step = Step::Cleanup;
            self.priority_player = None;
            return;
        };
        if from == Step::EndOfCombat {
            self.end_combat();
        }
        self.step = next_step;
        self.phase = next_step.phase();
        // The action that follows a skip comes first in this step (rule 614.10b).
        for skip in std::mem::take(&mut self.turn_plan.after_skip) {
            let Some(state) = self.battlefield.find(skip.source).map(|g| g.state.clone()) else {
                continue;
            };
            let controller = self.active_player;
            let mut context = self.ability_context(skip.source, &state);
            for effect in &skip.then {
                self.execute_effect(effect, controller, &mut context);
            }
        }
        if next_step == Step::PreCombatMain {
            self.advance_sagas();
        }
        self.check_step_triggers(next_step);
        self.priority_player = next_step.receives_priority().then_some(self.active_player);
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
