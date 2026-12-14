use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::object::GroupId;

impl Game {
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

    pub(crate) fn settle_library_order(&mut self) -> bool {
        let Some((seat, ids)) = self.pending_library_order.take() else {
            return false;
        };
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
