//! Targets an opponent picks while a spell is cast or an ability is put on the stack
//! (rules 601.7 and 602.3).
//!
//! The controller makes their own choices first, then the opponent chooses the targets that
//! say "of an opponent's choice" (rule 601.7b). With several opponents the controller first
//! decides which one of them chooses (rule 601.7a). Each step is one `ChooseTargets` request
//! that holds only the slots that seat answers.

use crate::decision::DecisionRequest;
use crate::game::Game;
use crate::object::{GroupId, PlayerId, TargetChoice};
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::target::{TargetChooser, TargetFilter, TargetSpec};

/// Which question of a staged target choice is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetStep {
    /// The controller's own slots.
    Controller,
    /// The controller picks which opponent chooses.
    PickOpponent,
    /// The chosen opponent's slots.
    Opponent,
}

/// A target choice split between the controller and an opponent.
#[derive(Clone, Debug)]
pub struct TargetStage {
    pub controller: usize,
    pub spell_group_id: GroupId,
    pub slots: Vec<TargetSpec>,
    pub legal: Vec<Vec<TargetChoice>>,
    pub chosen: Vec<Option<TargetChoice>>,
    pub opponent: Option<usize>,
    pub step: TargetStep,
    /// The slots the open question answers, in the order of its request.
    pub open: Vec<usize>,
    pub cancellable: bool,
    pub source_name: String,
    pub text: String,
}

/// What a decision on a staged target choice leads to.
pub enum StageOutcome {
    /// No staged choice is open, so the decision answers a plain request.
    NotStaged,
    /// The next question is open.
    Asked,
    /// Every slot has a target: the controller and the targets in slot order.
    Done(usize, Vec<TargetChoice>),
}

fn requires_opponent_control(filter: &Filter) -> bool {
    match filter {
        Filter::Controller(TargetController::Opponent) => true,
        Filter::And(parts) => parts.iter().any(requires_opponent_control),
        _ => false,
    }
}

/// The text and the asker of a staged question.
pub struct Asker {
    pub source_name: String,
    pub text: String,
}

impl Game {
    /// Builds the request for the targets of a spell or ability. When an opponent picks some
    /// of them, the choice is staged and the request is the first question.
    pub(crate) fn targets_request(
        &mut self,
        seat: usize,
        spell_group_id: GroupId,
        slots: Vec<TargetSpec>,
        legal: Vec<Vec<TargetChoice>>,
        cancellable: bool,
        asker: Asker,
    ) -> DecisionRequest {
        if slots.iter().all(|s| s.chooser == TargetChooser::Controller) {
            return DecisionRequest::ChooseTargets {
                seat,
                spell_group_id,
                targets: slots,
                legal_choices: legal,
                current: Vec::new(),
                cancellable,
                source_name: asker.source_name,
                text: asker.text,
                asked_for: None,
            };
        }
        let chosen = vec![None; slots.len()];
        self.target_stage = Some(TargetStage {
            controller: seat,
            spell_group_id,
            slots,
            legal,
            chosen,
            opponent: None,
            step: TargetStep::Controller,
            open: Vec::new(),
            cancellable,
            source_name: asker.source_name,
            text: asker.text,
        });
        self.next_stage_request()
            .expect("a staged choice has a first question")
    }

    /// The opponents that can still choose.
    fn choosing_opponents(&self, controller: usize) -> Vec<usize> {
        (0..self.players.len())
            .filter(|&s| s != controller && !self.players[s].lost)
            .collect()
    }

    /// Opens the next question of the staged choice, or returns `None` when every slot is
    /// answered.
    fn next_stage_request(&mut self) -> Option<DecisionRequest> {
        let mut stage = self.target_stage.take()?;
        let pending = |stage: &TargetStage, chooser: TargetChooser| -> Vec<usize> {
            (0..stage.slots.len())
                .filter(|&i| stage.chosen[i].is_none() && stage.slots[i].chooser == chooser)
                .collect()
        };
        let own = pending(&stage, TargetChooser::Controller);
        let theirs = pending(&stage, TargetChooser::Opponent);
        let request = if !own.is_empty() {
            stage.step = TargetStep::Controller;
            let (controller, cancellable) = (stage.controller, stage.cancellable);
            self.stage_question(&mut stage, controller, own, cancellable)
        } else if !theirs.is_empty() {
            let mut options = self.choosing_opponents(stage.controller);
            options.retain(|&o| {
                theirs
                    .iter()
                    .all(|&i| !self.slot_choices(&stage, i, o).is_empty())
            });
            if stage.opponent.is_none() && options.len() == 1 {
                stage.opponent = Some(options[0]);
            }
            match stage.opponent {
                Some(opponent) => {
                    stage.step = TargetStep::Opponent;
                    self.stage_question(&mut stage, opponent, theirs, false)
                }
                None => {
                    stage.step = TargetStep::PickOpponent;
                    stage.open = Vec::new();
                    DecisionRequest::ChooseTargets {
                        seat: stage.controller,
                        spell_group_id: stage.spell_group_id,
                        targets: vec![TargetSpec::single(TargetFilter::Opponent)],
                        legal_choices: vec![
                            options
                                .into_iter()
                                .map(|s| TargetChoice::Player(PlayerId(s)))
                                .collect(),
                        ],
                        current: Vec::new(),
                        cancellable: stage.cancellable,
                        source_name: stage.source_name.clone(),
                        text: stage.text.clone(),
                        asked_for: None,
                    }
                }
            }
        } else {
            self.target_stage = Some(stage);
            return None;
        };
        self.target_stage = Some(stage);
        Some(request)
    }

    /// What `seat` can pick for slot `i`: for "they control" the objects `seat` controls.
    fn slot_choices(&self, stage: &TargetStage, i: usize, seat: usize) -> Vec<TargetChoice> {
        let mut choices = stage.legal[i].clone();
        let they_control = matches!(
            &stage.slots[i].filter,
            TargetFilter::Permanent(f) if requires_opponent_control(f)
        );
        if seat != stage.controller && they_control {
            choices.retain(|c| match c {
                TargetChoice::Object(gid) => self
                    .battlefield
                    .groups
                    .iter()
                    .find(|g| g.id == *gid)
                    .is_some_and(|g| self.compute_characteristics(g).controller == seat),
                TargetChoice::Player(_) => true,
            });
        }
        choices
    }

    fn stage_question(
        &self,
        stage: &mut TargetStage,
        seat: usize,
        open: Vec<usize>,
        cancellable: bool,
    ) -> DecisionRequest {
        let mut targets = Vec::new();
        let mut legal_choices = Vec::new();
        for &i in &open {
            targets.push(stage.slots[i].clone());
            let choices = self.slot_choices(stage, i, seat);
            legal_choices.push(choices);
        }
        stage.open = open;
        DecisionRequest::ChooseTargets {
            seat,
            spell_group_id: stage.spell_group_id,
            targets,
            legal_choices,
            current: Vec::new(),
            cancellable,
            source_name: stage.source_name.clone(),
            text: stage.text.clone(),
            asked_for: (seat != stage.controller).then_some(stage.controller),
        }
    }

    /// Takes the answer to the open question of a staged choice.
    pub(crate) fn advance_target_stage(&mut self, answer: &[TargetChoice]) -> StageOutcome {
        let Some(stage) = self.target_stage.as_mut() else {
            return StageOutcome::NotStaged;
        };
        match stage.step {
            TargetStep::PickOpponent => {
                if let Some(TargetChoice::Player(p)) = answer.first() {
                    stage.opponent = Some(p.0);
                }
            }
            TargetStep::Controller | TargetStep::Opponent => {
                for (slot, choice) in stage.open.clone().into_iter().zip(answer) {
                    stage.chosen[slot] = Some(*choice);
                }
            }
        }
        if let Some(request) = self.next_stage_request() {
            self.pending_request = Some(request);
            return StageOutcome::Asked;
        }
        let stage = self.target_stage.take().expect("the stage is still open");
        let targets = stage.chosen.into_iter().flatten().collect();
        StageOutcome::Done(stage.controller, targets)
    }
}
