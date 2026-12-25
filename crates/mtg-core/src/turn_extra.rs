use crate::decision::{Decision, DecisionRequest};
use crate::game::Game;
use crate::object::{GroupId, ObjectState};
use crate::turn::Step;
use mtg_ir::Ability;
use mtg_ir::effect::{Effect, TurnChange, TurnPart};
use mtg_ir::replacement::ReplacementKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkipKind {
    Turn,
    Part(TurnPart),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddedWhen {
    AfterStep(Step),
    AfterPhase(crate::turn::Phase),
}

#[derive(Clone, Copy, Debug)]
pub struct AddedPart {
    pub when: AddedWhen,
    pub start: Step,
    pub until: Step,
}

#[derive(Clone, Copy, Debug)]
pub struct Detour {
    pub until: Step,
    pub resume: Step,
}

#[derive(Clone, Debug)]
pub struct SkipOffer {
    pub source: GroupId,
    pub part: TurnPart,
    pub then: Vec<Effect>,
}

#[derive(Clone, Debug, Default)]
pub struct TurnPlan {
    pub extra_turns: Vec<usize>,
    pub turn_order_from: Option<usize>,
    pub skips: Vec<(usize, SkipKind)>,
    pub added: Vec<AddedPart>,
    pub detours: Vec<Detour>,
    pub upkeep_ended: bool,
    pub main_phases: u32,
    pub offer: Option<SkipOffer>,
    pub after_skip: Vec<SkipOffer>,
}

fn first_step(part: TurnPart) -> Step {
    match part {
        TurnPart::Untap => Step::Untap,
        TurnPart::Upkeep => Step::Upkeep,
        TurnPart::Draw => Step::Draw,
        TurnPart::PrecombatMain => Step::PreCombatMain,
        TurnPart::Combat => Step::BeginningOfCombat,
        TurnPart::PostcombatMain => Step::PostCombatMain,
        TurnPart::EndStep => Step::EndStep,
    }
}

fn part_starting_at(step: Step) -> Option<TurnPart> {
    match step {
        Step::Untap => Some(TurnPart::Untap),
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
    pub(crate) fn is_upkeep_of(&self, seat: usize) -> bool {
        self.step == Step::Upkeep && self.active_player == seat
    }

    pub(crate) fn is_after_upkeep(&self) -> bool {
        self.turn_plan.upkeep_ended || !matches!(self.step, Step::Untap | Step::Upkeep)
    }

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

    /// The step after `step` in a turn with no added or skipped steps. The first-strike combat
    /// damage step happens only when a creature in combat has first strike or double strike
    /// (rule 510.4).
    fn step_following(&self, step: Step) -> Option<Step> {
        match step.next()? {
            Step::FirstStrikeCombatDamage if !self.has_first_strike_combatants() => {
                Some(Step::CombatDamage)
            }
            next => Some(next),
        }
    }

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
            if let Some(resume) = self.step_following(from) {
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
            self.step_following(from)
        };
        while let Some(step) = candidate {
            let Some(part) = part_starting_at(step) else {
                break;
            };
            if !self.skips_part(part) {
                break;
            }
            candidate = match part {
                TurnPart::Combat => Some(Step::PostCombatMain),
                _ => step.next(),
            };
        }
        candidate
    }

    pub(crate) fn skips_part(&mut self, part: TurnPart) -> bool {
        if self.static_skip(part, false).is_some() {
            return true;
        }
        let active = self.active_player;
        let next = self
            .turn_plan
            .skips
            .iter()
            .position(|(seat, kind)| *seat == active && *kind == SkipKind::Part(part));
        next.map(|i| self.turn_plan.skips.remove(i)).is_some()
    }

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

    pub(crate) fn seat_of_next_turn(&mut self, old_active: usize) -> (usize, Vec<usize>) {
        self.turn_plan.upkeep_ended = false;
        self.turn_plan.main_phases = 0;
        let mut left_seats = Vec::new();
        loop {
            let seat = match self.turn_plan.extra_turns.pop() {
                Some(seat) if self.players[seat].lost => continue,
                Some(seat) => {
                    self.turn_plan.turn_order_from.get_or_insert(old_active);
                    seat
                }
                None => {
                    let from = self.turn_plan.turn_order_from.take().unwrap_or(old_active);
                    let seat = self.next_alive(from);
                    let player_count = self.players.len();
                    let steps = (seat + player_count - from - 1) % player_count;
                    left_seats.extend((1..=steps).map(|step| (from + step) % player_count));
                    seat
                }
            };
            let skip = self
                .turn_plan
                .skips
                .iter()
                .position(|(s, kind)| *s == seat && *kind == SkipKind::Turn);
            let Some(skip) = skip else {
                return (seat, left_seats);
            };
            self.turn_plan.skips.remove(skip);
            self.turn_plan.turn_order_from.get_or_insert(seat);
        }
    }
}
