//! Piles: some effects separate objects into piles that another player picks from (rule 700.3).

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;

/// The cards of a pile effect while its players decide (rules 700.3, 700.3b, 700.3c).
/// The cards stay in the library until the piles are put where the effect says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PileState {
    pub library_owner: usize,
    pub cards: Vec<ObjectState>,
    /// The cards that the separating player put in the first pile, once they have.
    pub first_pile: Option<Vec<usize>>,
    /// The player who separates the cards.
    pub separator: usize,
    /// The player who picks a pile.
    pub picker: usize,
}

impl Game {
    /// The next player after `seat` in turn order who has not lost.
    fn next_other_player(&self, seat: usize) -> usize {
        let count = self.players.len();
        (1..count)
            .map(|d| (seat + d) % count)
            .find(|s| !self.players[*s].lost)
            .unwrap_or(seat)
    }

    /// Starts a pile effect: the top `count` cards of the controller's library are revealed and
    /// the separating player is asked to split them into two piles (rule 700.3).
    pub(crate) fn begin_piles(
        &mut self,
        controller: usize,
        count: u32,
        opponent_separates: bool,
        context: &mut ResolutionContext,
    ) {
        let mut cards: Vec<ObjectState> = Vec::new();
        'outer: for run in &self.players[controller].library.runs {
            let times = run.qty.to_usize().unwrap_or(1);
            for _ in 0..times {
                if cards.len() >= count as usize {
                    break 'outer;
                }
                cards.push(run.state.clone());
            }
        }
        if cards.is_empty() {
            return;
        }
        let opponent = self.next_other_player(controller);
        let (separator, picker) = if opponent_separates {
            (opponent, controller)
        } else {
            (controller, opponent)
        };
        let names: Vec<String> = cards.iter().map(|c| self.object_name(c)).collect();
        context.pending_piles = Some(PileState {
            library_owner: controller,
            cards,
            first_pile: None,
            separator,
            picker,
        });
        self.pending_request = Some(DecisionRequest::SeparatePiles {
            seat: separator,
            cards: names,
        });
    }

    /// The separating player says which revealed cards make up the first pile; the rest make up
    /// the second (rules 700.3a, 700.3d). A pile can be empty.
    pub(crate) fn apply_separate_piles(
        &mut self,
        first_pile: Vec<usize>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::SeparatePiles { cards, .. }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not separating piles".to_string(),
            ));
        };
        for (i, c) in first_pile.iter().enumerate() {
            if *c >= cards.len() || first_pile[..i].contains(c) {
                return Err(DecisionError::InvalidDecision(format!(
                    "Card {c} is not a card to separate or is in the pile twice"
                )));
            }
        }
        let Some(res) = self.pending_resolution.as_mut() else {
            return Err(DecisionError::InvalidDecision(
                "No effect is waiting for piles".to_string(),
            ));
        };
        let Some(state) = res.context.pending_piles.as_mut() else {
            return Err(DecisionError::InvalidDecision(
                "No effect is waiting for piles".to_string(),
            ));
        };
        state.first_pile = Some(first_pile.clone());
        let picker = state.picker;
        let first_names: Vec<String> = first_pile.iter().map(|i| cards[*i].clone()).collect();
        let second_names: Vec<String> = (0..cards.len())
            .filter(|i| !first_pile.contains(i))
            .map(|i| cards[i].clone())
            .collect();
        self.decision_log
            .push(Decision::SeparatePiles { first_pile });
        self.pending_request = Some(DecisionRequest::ChoosePile {
            seat: picker,
            piles: vec![first_names, second_names],
        });
        Ok(())
    }

    /// The picking player chooses a pile. It goes to the hand of the effect's controller and the
    /// other pile goes to their graveyard.
    pub(crate) fn apply_choose_pile(&mut self, pile: usize) -> Result<(), DecisionError> {
        if !matches!(
            self.pending_request,
            Some(DecisionRequest::ChoosePile { .. })
        ) {
            return Err(DecisionError::InvalidDecision(
                "Not choosing a pile".to_string(),
            ));
        }
        if pile > 1 {
            return Err(DecisionError::InvalidDecision(
                "There are only two piles".to_string(),
            ));
        }
        let Some(mut res) = self.pending_resolution.take() else {
            return Err(DecisionError::InvalidDecision(
                "No effect is waiting for piles".to_string(),
            ));
        };
        let Some(state) = res.context.pending_piles.take() else {
            self.pending_resolution = Some(res);
            return Err(DecisionError::InvalidDecision(
                "No effect is waiting for piles".to_string(),
            ));
        };
        self.decision_log.push(Decision::ChoosePile { pile });
        self.pending_request = None;
        if res.context.manifest_dread {
            // The card in the chosen pile is manifested; the other goes to the graveyard.
            res.context.manifest_dread = false;
            let owner = state.library_owner;
            let mut next_gid = self.next_group_id;
            let removed = self.players[owner].library.pop_top(state.cards.len(), || {
                let id = GroupId(next_gid);
                next_gid += 1;
                id
            });
            self.next_group_id = next_gid;
            drop(removed);
            for (i, card) in state.cards.into_iter().enumerate() {
                let gid = self.gen_group_id();
                if i == pile {
                    self.put_face_down(
                        owner,
                        Group::new(gid, Qty::ONE, card),
                        false,
                        ZoneId::Library(owner),
                    );
                } else {
                    let mut card = card;
                    card.become_new_object();
                    self.players[owner]
                        .graveyard
                        .push_top(Group::new(gid, Qty::ONE, card));
                    self.game_events.push(GameEvent {
                        kind: GameEventKind::ZoneChange {
                            object: gid,
                            from: ZoneId::Library(owner),
                            to: ZoneId::Graveyard(owner),
                        },
                        qty: Qty::ONE,
                    });
                }
            }
            self.pending_resolution = Some(res);
            self.continue_resolution();
            self.release_pins();
            return Ok(());
        }
        let first = state.first_pile.clone().unwrap_or_default();
        let owner = state.library_owner;
        // The cards leave the library together, then each goes where its pile says.
        let mut next_gid = self.next_group_id;
        let removed = self.players[owner].library.pop_top(state.cards.len(), || {
            let id = GroupId(next_gid);
            next_gid += 1;
            id
        });
        self.next_group_id = next_gid;
        drop(removed);
        for (i, card) in state.cards.into_iter().enumerate() {
            let in_first = first.contains(&i);
            let to_hand = (pile == 0) == in_first;
            let gid = self.gen_group_id();
            let (to, qty) = (
                if to_hand {
                    ZoneId::Hand(owner)
                } else {
                    ZoneId::Graveyard(owner)
                },
                Qty::ONE,
            );
            if to_hand {
                self.players[owner]
                    .hand
                    .insert(card, qty.clone(), false, gid);
            } else {
                self.players[owner]
                    .graveyard
                    .push_top(Group::new(gid, qty.clone(), card));
            }
            self.game_events.push(GameEvent {
                kind: GameEventKind::ZoneChange {
                    object: gid,
                    from: ZoneId::Library(owner),
                    to,
                },
                qty,
            });
        }
        self.pending_resolution = Some(res);
        self.continue_resolution();
        self.release_pins();
        Ok(())
    }
}
