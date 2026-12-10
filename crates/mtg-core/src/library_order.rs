//! Arranging cards that were put into a library at the same time (rule 401.4).
//!
//! The owner of the cards puts them in any order they like. The order is not revealed to the
//! other players: the request goes only to the owner, and the other seats see only the count.

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::object::GroupId;

impl Game {
    /// Notes that `landed` cards just went into the library of `seat` as one block, so their
    /// owner arranges them (rule 401.4). One card, or one pile of equal cards, has no order.
    pub(crate) fn note_library_block(&mut self, seat: usize, landed: &[GroupId]) {
        let mut ids: Vec<GroupId> = Vec::new();
        for id in landed {
            if !ids.contains(id) && self.players[seat].library.find(*id).is_some() {
                ids.push(*id);
            }
        }
        if ids.len() >= 2 {
            self.pending_library_order = Some((seat, ids));
        }
    }

    /// Asks the owner of the block of cards put into a library to arrange them. Returns true
    /// when a request is pending.
    pub(crate) fn settle_library_order(&mut self) -> bool {
        let Some((seat, ids)) = self.pending_library_order.take() else {
            return false;
        };
        // The cards in the order they now have, top first.
        let cards: Vec<GroupId> = self.players[seat]
            .library
            .runs
            .iter()
            .filter(|g| ids.contains(&g.id))
            .map(|g| g.id)
            .collect();
        if cards.len() < 2 {
            return false;
        }
        let card_ids = cards
            .iter()
            .map(
                |id| match self.players[seat].library.find(*id).map(|g| &g.state.kind) {
                    Some(crate::object::ObjectKind::Card(card_id)) => card_id.clone(),
                    _ => String::new(),
                },
            )
            .collect();
        self.pending_request = Some(DecisionRequest::OrderLibraryCards {
            seat,
            cards,
            card_ids,
        });
        true
    }

    pub(crate) fn apply_order_library_cards(
        &mut self,
        order: Vec<GroupId>,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::OrderLibraryCards { seat, cards, .. }) =
            self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not arranging cards put into a library".to_string(),
            ));
        };
        let mut sorted_given = order.clone();
        let mut sorted_cards = cards.clone();
        sorted_given.sort_by_key(|g| g.0);
        sorted_cards.sort_by_key(|g| g.0);
        if sorted_given != sorted_cards {
            return Err(DecisionError::InvalidDecision(
                "The order must name each of the cards once".to_string(),
            ));
        }
        self.pending_request = None;
        let library = &mut self.players[seat].library;
        let start = library
            .runs
            .iter()
            .position(|g| cards.contains(&g.id))
            .unwrap_or(0);
        let mut block = Vec::new();
        for id in &order {
            if let Some(i) = library.runs.iter().position(|g| g.id == *id) {
                block.push(library.runs.remove(i));
            }
        }
        for (offset, group) in block.into_iter().enumerate() {
            library.runs.insert(start + offset, group);
        }
        self.decision_log
            .push(Decision::OrderLibraryCards { order });
        Ok(())
    }
}
