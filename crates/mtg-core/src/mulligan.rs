//! Opening hands and mulligans (rule 103.5).

use crate::decision::DecisionError;
use crate::game::*;
use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use crate::replay::FreeMulligan;

impl Game {
    pub(crate) fn redraw_opening_hand(&mut self, seat: usize) {
        let hand_groups = std::mem::take(&mut self.players[seat].hand.groups);
        let library_runs = std::mem::take(&mut self.players[seat].library.runs);
        let mut counted: Vec<(ObjectState, Qty)> = Vec::new();
        let all = hand_groups
            .into_iter()
            .map(|g| (g.state, g.qty))
            .chain(library_runs.into_iter().map(|g| (g.state, g.qty)));
        for (state, qty) in all {
            if let Some(entry) = counted.iter_mut().find(|(s, _)| *s == state) {
                entry.1 += &qty;
            } else {
                counted.push((state, qty));
            }
        }

        for (state, qty) in self.rng.shuffle_multiset(counted) {
            let gid = self.gen_group_id();
            self.players[seat]
                .library
                .push_bottom(Group::new(gid, qty, state));
        }

        self.draw_cards(seat, self.config.starting_hand_size);
    }

    pub(crate) fn mulligans_owed(&self, seat: usize) -> usize {
        let taken = self.players[seat].mulligan_count as usize;
        let is_first_free = match self.config.free_mulligan {
            FreeMulligan::Never => false,
            FreeMulligan::Multiplayer => self.players.len() > 2,
            FreeMulligan::Always => true,
        };
        let owed = if is_first_free {
            taken.saturating_sub(1)
        } else {
            taken
        };
        let hand = self.players[seat]
            .hand
            .total_count()
            .to_usize()
            .unwrap_or(0);
        owed.min(hand)
    }

    pub(crate) fn validate_hand_picks(
        &self,
        seat: usize,
        ids: &[GroupId],
        allowed: &[GroupId],
        expected: usize,
    ) -> Result<(), DecisionError> {
        if ids.len() != expected {
            return Err(DecisionError::InvalidDecision(format!(
                "Expected {expected} cards, got {}",
                ids.len()
            )));
        }
        let mut wanted: std::collections::BTreeMap<GroupId, usize> =
            std::collections::BTreeMap::new();
        for id in ids {
            if !allowed.contains(id) {
                return Err(DecisionError::ObjectNotFound(id.0));
            }
            *wanted.entry(*id).or_insert(0) += 1;
        }
        for (id, n) in wanted {
            let group = self.players[seat]
                .hand
                .find(id)
                .ok_or(DecisionError::ObjectNotFound(id.0))?;
            if group.qty < Qty::from(n) {
                return Err(DecisionError::InsufficientQuantity);
            }
        }
        Ok(())
    }
}
