//! Hidden-information sampling for search.

use crate::game::*;
use crate::object::{Group, GroupId, ObjectKind, ObjectState, PlayerId};
use crate::qty::Qty;
use crate::rng::Rng;

impl Game {
    /// Determinizes the game state from the perspective of `seat`:
    /// keeps everything visible in `seat_view(seat)`, and redeals every hidden card
    /// (other seats' hands, all library orders) from the pool of unseen cards for that seat's owner,
    /// preserving the exact count of each zone.
    pub fn determinize(&self, seat: usize, rng: &mut Rng) -> Game {
        let mut det = self.clone();
        if seat >= det.players.len() {
            return det;
        }

        for p_idx in 0..det.players.len() {
            let mut remaining_cards: Vec<String> =
                det.decks.get(p_idx).cloned().unwrap_or_default();

            let mut remove_card = |cid: &str| {
                if let Some(pos) = remaining_cards.iter().position(|c| c == cid) {
                    remaining_cards.swap_remove(pos);
                }
            };

            for g in &det.battlefield.groups {
                if g.state.owner == PlayerId(p_idx) {
                    if let ObjectKind::Card(cid) = &g.state.kind {
                        let count = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..count {
                            remove_card(cid);
                        }
                    }
                }
            }
            for g in &det.stack.runs {
                if g.state.owner == PlayerId(p_idx) {
                    if let ObjectKind::Card(cid) = &g.state.kind {
                        let count = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..count {
                            remove_card(cid);
                        }
                    }
                }
            }
            for g in &det.exile.groups {
                if g.state.owner == PlayerId(p_idx) {
                    if let ObjectKind::Card(cid) = &g.state.kind {
                        let count = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..count {
                            remove_card(cid);
                        }
                    }
                }
            }
            for g in &det.command.groups {
                if g.state.owner == PlayerId(p_idx) {
                    if let ObjectKind::Card(cid) = &g.state.kind {
                        let count = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..count {
                            remove_card(cid);
                        }
                    }
                }
            }
            for pl in &det.players {
                for g in &pl.graveyard.runs {
                    if g.state.owner == PlayerId(p_idx) {
                        if let ObjectKind::Card(cid) = &g.state.kind {
                            let count = g.qty.to_usize().unwrap_or(1);
                            for _ in 0..count {
                                remove_card(cid);
                            }
                        }
                    }
                }
            }
            if p_idx == seat {
                for g in &det.players[p_idx].hand.groups {
                    if let ObjectKind::Card(cid) = &g.state.kind {
                        let count = g.qty.to_usize().unwrap_or(1);
                        for _ in 0..count {
                            remove_card(cid);
                        }
                    }
                }
            }

            rng.shuffle(&mut remaining_cards);

            // A commander that went to a hand or library is known to every player, so the
            // redeal keeps it where it is (rule 903.3).
            let kept_hand: Vec<Group> = if p_idx != seat {
                det.players[p_idx]
                    .hand
                    .groups
                    .iter()
                    .filter(|g| g.state.commander.is_some())
                    .cloned()
                    .collect()
            } else {
                Vec::new()
            };
            let kept_library: Vec<Group> = det.players[p_idx]
                .library
                .runs
                .iter()
                .filter(|g| g.state.commander.is_some())
                .cloned()
                .collect();

            if p_idx != seat {
                let target_hand_count = det.players[p_idx]
                    .hand
                    .total_count()
                    .to_usize()
                    .unwrap_or(0)
                    .saturating_sub(kept_hand.len());
                det.players[p_idx].hand.groups.clear();
                for g in kept_hand {
                    let gid = GroupId(det.next_group_id);
                    det.next_group_id += 1;
                    det.players[p_idx].hand.insert(g.state, g.qty, false, gid);
                }
                for _ in 0..target_hand_count {
                    let cid = remaining_cards.pop().unwrap_or_else(|| {
                        det.decks
                            .get(p_idx)
                            .and_then(|d| d.first().cloned())
                            .unwrap_or_default()
                    });
                    let gid = GroupId(det.next_group_id);
                    det.next_group_id += 1;
                    let state = ObjectState::new_card(cid, PlayerId(p_idx));
                    det.players[p_idx].hand.insert(state, Qty::ONE, false, gid);
                }
            }

            let target_library_count = det.players[p_idx]
                .library
                .total_count()
                .to_usize()
                .unwrap_or(0)
                .saturating_sub(kept_library.len());
            det.players[p_idx].library.runs.clear();

            let mut counted: Vec<(ObjectState, Qty)> = Vec::new();
            for _ in 0..target_library_count {
                let cid = remaining_cards.pop().unwrap_or_else(|| {
                    det.decks
                        .get(p_idx)
                        .and_then(|d| d.first().cloned())
                        .unwrap_or_default()
                });
                let state = ObjectState::new_card(cid, PlayerId(p_idx));
                if let Some(entry) = counted.iter_mut().find(|(s, _)| *s == state) {
                    entry.1 += &Qty::ONE;
                } else {
                    counted.push((state, Qty::ONE));
                }
            }

            for (state, qty) in rng.shuffle_multiset(counted) {
                let gid = GroupId(det.next_group_id);
                det.next_group_id += 1;
                det.players[p_idx]
                    .library
                    .push_bottom(Group::new(gid, qty, state));
            }
            for g in kept_library {
                det.players[p_idx].library.push_top(g);
            }
        }

        det.bump_characteristics_generation();
        det
    }
}
