//! Piles: some effects separate objects into piles that another player picks from (rule 700.3).

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind, ObjectState};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use serde::{Deserialize, Serialize};

/// A card in a pile, as the players who split and pick the piles see it (rule 700.3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PileCard {
    pub name: String,
    /// The id of the card, so a client can show its picture.
    pub card_id: Option<String>,
}

/// What happens to the pile a player picks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum PilePurpose {
    /// Its cards go to the hand and the other pile goes to the graveyard (rule 700.3).
    Hand,
    /// Its one card is manifested and the other one goes to the graveyard (rule 701.62a).
    Manifest,
    /// One card of it, picked at random, goes from exile to its owner's graveyard (rule 406.4).
    ExileToGraveyard,
}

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
    /// What the players see of a card that is in a pile.
    pub(crate) fn pile_card(&self, card: &ObjectState) -> PileCard {
        PileCard {
            name: self.object_name(card),
            card_id: match &card.kind {
                ObjectKind::Card(id) => Some(id.clone()),
                _ => None,
            },
        }
    }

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
        let shown = cards.iter().map(|c| self.pile_card(c)).collect();
        context.pending_piles = Some(PileState {
            library_owner: controller,
            cards,
            first_pile: None,
            separator,
            picker,
        });
        self.pending_request = Some(DecisionRequest::SeparatePiles {
            seat: separator,
            cards: shown,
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
        let first = first_pile.iter().map(|i| cards[*i].clone()).collect();
        let second = (0..cards.len())
            .filter(|i| !first_pile.contains(i))
            .map(|i| cards[i].clone())
            .collect();
        self.decision_log
            .push(Decision::SeparatePiles { first_pile });
        self.pending_request = Some(DecisionRequest::ChoosePile {
            seat: picker,
            piles: vec![first, second],
            purpose: PilePurpose::Hand,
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
        let exile_pile_count = self
            .pending_resolution
            .as_ref()
            .map(|r| r.context.pending_exile_piles.len())
            .unwrap_or(0);
        if exile_pile_count > 0 {
            if pile >= exile_pile_count {
                return Err(DecisionError::InvalidDecision(
                    "Chosen pile index out of range".to_string(),
                ));
            }
            let Some(mut res) = self.pending_resolution.take() else {
                return Err(DecisionError::InvalidDecision(
                    "No effect is waiting for piles".to_string(),
                ));
            };
            self.decision_log.push(Decision::ChoosePile { pile });
            self.pending_request = None;
            let exile_piles = std::mem::take(&mut res.context.pending_exile_piles);
            self.put_random_exiled_from_pile(&exile_piles[pile]);
            self.pending_resolution = Some(res);
            self.continue_resolution();
            self.release_pins();
            return Ok(());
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
