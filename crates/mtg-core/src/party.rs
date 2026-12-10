//! Choosing a party from among creatures a player controls (rule 700.8d).

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::object::GroupId;
use crate::player_stats::{PARTY_TYPES, party_size};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::card_type::CardType;

/// The players who still choose a party and the creatures each one kept (rule 700.8d).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PartyState {
    /// The seats that have not chosen yet, in turn order starting with the active player.
    pub waiting: Vec<usize>,
    /// What each player chose, as the creatures that stay.
    pub chosen: Vec<(usize, Vec<GroupId>)>,
}

impl Game {
    /// The creatures a player controls that have at least one party creature type, with the
    /// types each one can fill (as positions in `PARTY_TYPES`) and how many such creatures a
    /// group holds.
    pub(crate) fn party_candidates(&self, seat: usize) -> Vec<(GroupId, Vec<usize>, usize)> {
        let mut out = Vec::new();
        for group in &self.battlefield.groups {
            let chars = self.compute_characteristics(group);
            if chars.controller != seat || !chars.card_types.contains(&CardType::Creature) {
                continue;
            }
            let types: Vec<usize> = PARTY_TYPES
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    chars.subtypes.iter().any(|s| {
                        s.eq_ignore_ascii_case(t) || s == mtg_ir::continuous::ALL_CREATURE_TYPES
                    })
                })
                .map(|(i, _)| i)
                .collect();
            if types.is_empty() {
                continue;
            }
            let qty = group
                .qty
                .to_usize()
                .map_or(PARTY_TYPES.len(), |n| n.min(PARTY_TYPES.len()));
            out.push((group.id, types, qty));
        }
        out
    }

    /// Starts an effect where each player chooses a party and sacrifices the other creatures
    /// they control (rule 700.8d). The active player chooses first.
    pub(crate) fn begin_party_choice(&mut self, context: &mut ResolutionContext) {
        let count = self.players.len();
        let waiting: Vec<usize> = (0..count)
            .map(|d| (self.active_player + d) % count)
            .filter(|s| !self.players[*s].lost)
            .collect();
        context.pending_party = Some(PartyState {
            waiting,
            chosen: Vec::new(),
        });
        self.ask_next_party(context);
    }

    /// Asks the next waiting player for their party, or sacrifices the rest once all chose.
    fn ask_next_party(&mut self, context: &mut ResolutionContext) {
        loop {
            let Some(state) = context.pending_party.as_mut() else {
                return;
            };
            let Some(&seat) = state.waiting.first() else {
                break;
            };
            let candidates = self.party_candidates(seat);
            if candidates.is_empty() {
                state.waiting.remove(0);
                state.chosen.push((seat, Vec::new()));
                continue;
            }
            self.pending_request = Some(DecisionRequest::ChooseParty {
                seat,
                options: candidates.iter().map(|(id, _, _)| *id).collect(),
            });
            return;
        }
        // Everyone has chosen: each player sacrifices the creatures outside their party.
        let Some(state) = context.pending_party.take() else {
            return;
        };
        for (seat, kept) in state.chosen {
            let doomed: Vec<(GroupId, Qty)> = self
                .battlefield
                .groups
                .iter()
                .filter_map(|g| {
                    let chars = self.compute_characteristics(g);
                    if chars.controller != seat || !chars.card_types.contains(&CardType::Creature) {
                        return None;
                    }
                    let keep = kept.iter().filter(|k| **k == g.id).count();
                    let rest = &g.qty - &Qty::from(keep);
                    rest.is_positive().then_some((g.id, rest))
                })
                .collect();
            for (gid, qty) in doomed {
                let Some(group) = self.battlefield.find(gid) else {
                    continue;
                };
                let owner = group.state.owner.0;
                let state_copy = group.state.clone();
                self.record_battlefield_lki(gid, state_copy);
                self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                    object: gid,
                    from: ZoneId::Battlefield,
                    to: ZoneId::Graveyard(owner),
                    qty,
                });
            }
        }
    }

    /// A player names the creatures of their party (rule 700.8d): up to one creature for each
    /// party type, each creature filling a slot of a type it has.
    pub(crate) fn apply_choose_party(
        &mut self,
        creatures: Vec<GroupId>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseParty { seat, options }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing a party".to_string(),
            ));
        };
        let candidates = self.party_candidates(seat);
        let mut wanted: Vec<(Vec<usize>, usize)> = Vec::new();
        for gid in creatures.iter().collect::<std::collections::BTreeSet<_>>() {
            let times = creatures.iter().filter(|c| *c == gid).count();
            let Some((_, types, qty)) = candidates.iter().find(|(id, _, _)| id == gid) else {
                return Err(DecisionError::InvalidDecision(
                    "That creature cannot be in the party".to_string(),
                ));
            };
            if !options.contains(gid) || times > *qty {
                return Err(DecisionError::InvalidDecision(
                    "That creature cannot be in the party".to_string(),
                ));
            }
            wanted.push((types.clone(), times));
        }
        if party_size(&wanted) != creatures.len() {
            return Err(DecisionError::InvalidDecision(
                "A party has up to one creature of each party type".to_string(),
            ));
        }
        let Some(mut res) = self.pending_resolution.take() else {
            return Err(DecisionError::InvalidDecision(
                "No effect is waiting for a party".to_string(),
            ));
        };
        self.decision_log.push(Decision::ChooseParty {
            creatures: creatures.clone(),
        });
        self.pending_request = None;
        if let Some(state) = res.context.pending_party.as_mut()
            && !state.waiting.is_empty()
        {
            let seat = state.waiting.remove(0);
            state.chosen.push((seat, creatures));
        }
        self.ask_next_party(&mut res.context);
        let asking = self.pending_request.is_some();
        self.pending_resolution = Some(res);
        if asking {
            return Ok(());
        }
        self.continue_resolution();
        self.release_pins();
        Ok(())
    }
}
