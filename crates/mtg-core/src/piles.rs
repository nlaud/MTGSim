use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind, ObjectState};
use crate::qty::Qty;
use crate::resolution::{PendingResolutionChoice, ResolutionContext};
use crate::zone::ZoneId;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PileCard {
    pub name: String,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PileState {
    pub library_owner: usize,
    pub cards: Vec<ObjectState>,
    pub first_pile: Option<Vec<usize>>,
    pub separator: usize,
    pub picker: usize,
}

impl Game {
    pub(crate) fn pile_card(&self, card: &ObjectState) -> PileCard {
        PileCard {
            name: self.public_object_name(card),
            card_id: match &card.kind {
                ObjectKind::Card(id) => Some(id.clone()),
                _ => None,
            },
        }
    }

    fn next_other_player(&self, seat: usize) -> usize {
        let count = self.players.len();
        (1..count)
            .map(|d| (seat + d) % count)
            .find(|s| !self.players[*s].lost)
            .unwrap_or(seat)
    }

    pub(crate) fn begin_piles(
        &mut self,
        controller: usize,
        count: u32,
        opponent_separates: bool,
        context: &mut ResolutionContext,
    ) {
        let mut cards: Vec<ObjectState> = Vec::new();
        'outer: for run in self.players[controller].library.iter_top_to_bottom() {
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
        context.pending = Some(PendingResolutionChoice::Piles {
            state: PileState {
                library_owner: controller,
                cards,
                first_pile: None,
                separator,
                picker,
            },
            manifest_dread: false,
        });
        self.pending_request = Some(DecisionRequest::SeparatePiles {
            seat: separator,
            cards: shown,
        });
    }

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
        let Some(PendingResolutionChoice::Piles { state, .. }) = res.context.pending.as_mut()
        else {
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

    pub(crate) fn apply_choose_pile(&mut self, pile: usize) -> Result<(), DecisionError> {
        if !matches!(
            self.pending_request,
            Some(DecisionRequest::ChoosePile { .. })
        ) {
            return Err(DecisionError::InvalidDecision(
                "Not choosing a pile".to_string(),
            ));
        }
        let Some(mut res) = self.pending_resolution.take() else {
            return Err(DecisionError::InvalidDecision(
                "No effect is waiting for piles".to_string(),
            ));
        };
        let (state, manifest_dread) = match res.context.pending.take() {
            Some(PendingResolutionChoice::ExilePiles(exile_piles)) => {
                if pile >= exile_piles.len() {
                    res.context.pending = Some(PendingResolutionChoice::ExilePiles(exile_piles));
                    self.pending_resolution = Some(res);
                    return Err(DecisionError::InvalidDecision(
                        "Chosen pile index out of range".to_string(),
                    ));
                }
                self.decision_log.push(Decision::ChoosePile { pile });
                self.pending_request = None;
                self.put_random_exiled_from_pile(&exile_piles[pile]);
                self.pending_resolution = Some(res);
                self.continue_resolution();
                self.release_pins();
                return Ok(());
            }
            Some(PendingResolutionChoice::Piles {
                state,
                manifest_dread,
            }) => {
                if pile > 1 {
                    res.context.pending = Some(PendingResolutionChoice::Piles {
                        state,
                        manifest_dread,
                    });
                    self.pending_resolution = Some(res);
                    return Err(DecisionError::InvalidDecision(
                        "There are only two piles".to_string(),
                    ));
                }
                (state, manifest_dread)
            }
            other => {
                res.context.pending = other;
                self.pending_resolution = Some(res);
                return Err(DecisionError::InvalidDecision(
                    "No effect is waiting for piles".to_string(),
                ));
            }
        };
        self.decision_log.push(Decision::ChoosePile { pile });
        self.pending_request = None;
        if manifest_dread {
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
                    let group = Group::new(gid, Qty::ONE, card);
                    if self.cant_manifest(owner, &group) {
                        self.players[owner].library.push_top(group);
                    } else {
                        let manifested =
                            self.put_face_down(owner, group, false, ZoneId::Library(owner));
                        self.note_manifested(Some(manifested), &mut res.context);
                    }
                } else {
                    let mut card = card;
                    card.become_new_object();
                    let gid =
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
            self.keyword_action_done(mtg_ir::KeywordAction::ManifestDread, owner, None);
            self.pending_resolution = Some(res);
            self.continue_resolution();
            self.release_pins();
            return Ok(());
        }
        let first = state.first_pile.clone().unwrap_or_default();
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
            let in_first = first.contains(&i);
            let to_hand = (pile == 0) == in_first;
            let new_gid = self.gen_group_id();
            let (to, qty) = (
                if to_hand {
                    ZoneId::Hand(owner)
                } else {
                    ZoneId::Graveyard(owner)
                },
                Qty::ONE,
            );
            let gid = if to_hand {
                self.players[owner].hand.insert(
                    card,
                    qty.clone(),
                    crate::PilePin::Unpinned,
                    new_gid,
                )
            } else {
                self.players[owner]
                    .graveyard
                    .push_top(Group::new(new_gid, qty.clone(), card))
            };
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
