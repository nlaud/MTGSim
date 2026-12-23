use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{Game, LogEvent};
use crate::qty::Qty;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::Effect;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ballot {
    pub seat: usize,
    pub optional: bool,
}

impl Game {
    pub(crate) fn action_vote(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Vote { options } = eff else {
            return;
        };
        let n = self.players.len();
        let ballots = (0..n)
            .map(|off| (controller + off) % n)
            .filter(|&seat| !self.players[seat].lost)
            .flat_map(|seat| self.ballots_of(seat))
            .collect();
        self.last_votes.clear();
        self.ask_next_vote(options.clone(), ballots, Vec::new(), context);
    }

    fn ballots_of(&self, seat: usize) -> Vec<Ballot> {
        let mut extra = Vec::new();
        for (modification, copies) in self.static_modifications_of(seat) {
            if let ContinuousModification::ExtraVotes { count, optional } = modification {
                extra.extend(std::iter::repeat_n(
                    Ballot { seat, optional },
                    (count as usize).saturating_mul(copies),
                ));
            }
        }
        extra.sort_by_key(|ballot| ballot.optional);
        let own = Ballot {
            seat,
            optional: false,
        };
        std::iter::once(own).chain(extra).collect()
    }

    pub(crate) fn votes_for(&self, choice: &str) -> Qty {
        Qty::from(
            self.last_votes
                .iter()
                .filter(|(_, label)| label == choice)
                .count() as u32,
        )
    }

    pub(crate) fn won_vote(&self, choice: &str, or_tied: bool) -> bool {
        let votes = self.votes_for(choice);
        let best_other = self
            .last_votes
            .iter()
            .filter(|(_, label)| label != choice)
            .map(|(_, label)| self.votes_for(label))
            .max()
            .unwrap_or(Qty::ZERO);
        votes > best_other || (or_tied && votes == best_other)
    }

    fn ask_next_vote(
        &mut self,
        options: Vec<String>,
        ballots: Vec<Ballot>,
        votes: Vec<(usize, String)>,
        context: &mut ResolutionContext,
    ) {
        let Some(ballot) = ballots.first().copied() else {
            self.last_votes = votes;
            return;
        };
        let asker = self.stack_group_asker(context.source);
        context.pending = Some(PendingResolutionChoice::Vote {
            options: options.clone(),
            ballots,
            votes: votes.clone(),
        });
        self.pending_request = Some(DecisionRequest::ChooseVote {
            seat: ballot.seat,
            options,
            optional: ballot.optional,
            votes_so_far: votes,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    pub(crate) fn apply_choose_vote(&mut self, choice: Option<usize>) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseVote {
            seat,
            options,
            optional,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision("No vote is pending".into()));
        };
        let label = match choice {
            Some(index) => Some(options.get(index).cloned().ok_or_else(|| {
                DecisionError::InvalidDecision("Vote choice index out of range".into())
            })?),
            None if optional => None,
            None => {
                return Err(DecisionError::InvalidDecision(
                    "This vote is not optional".into(),
                ));
            }
        };
        let Some(mut res) = self.pending_resolution.take() else {
            return Err(DecisionError::InvalidDecision(
                "No pending resolution for vote".into(),
            ));
        };
        let (options, mut ballots, mut votes) = match res.context.pending.take() {
            Some(PendingResolutionChoice::Vote {
                options,
                ballots,
                votes,
            }) => (options, ballots, votes),
            other => {
                res.context.pending = other;
                self.pending_resolution = Some(res);
                return Err(DecisionError::InvalidDecision(
                    "Unexpected pending choice for vote".into(),
                ));
            }
        };
        self.pending_request = None;
        self.decision_log.push(Decision::ChooseVote { choice });
        if let Some(label) = label {
            self.log_events.push(LogEvent::Note(format!(
                "Seat {} votes for {}",
                seat + 1,
                label
            )));
            votes.push((seat, label));
        }
        ballots.remove(0);
        self.ask_next_vote(options, ballots, votes, &mut res.context);
        self.pending_resolution = Some(res);
        if self.pending_request.is_none() {
            self.resume_resolution_after_choice();
        }
        Ok(())
    }
}
