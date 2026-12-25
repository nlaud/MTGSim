use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{DecisionOutcome, Game, LogEvent};
use crate::object::{GroupId, ObjectKind};
use mtg_ir::Filter;
use mtg_ir::card_face::CardFace;
use mtg_ir::cost::Cost;
use mtg_ir::mana::ManaCost;

impl Game {
    pub(crate) fn behold_cost(face: &CardFace) -> Option<(&Filter, &String, &Option<ManaCost>)> {
        face.additional_costs.iter().find_map(|cost| match cost {
            Cost::Behold {
                filter,
                quality,
                or_pay,
            } => Some((filter, quality, or_pay)),
            _ => None,
        })
    }

    pub(crate) fn behold_options(
        &self,
        seat: usize,
        spell: GroupId,
        filter: &Filter,
    ) -> Vec<GroupId> {
        let in_hand = self.players[seat].hand.groups.iter().filter(|g| {
            (g.id != spell || g.qty > crate::qty::Qty::ONE)
                && matches!(g.state.kind, ObjectKind::Card(_))
                && self.state_matches_filter(&g.state, filter, Some(spell), seat)
        });
        let on_battlefield = self.battlefield.groups.iter().filter(|g| {
            self.effective_controller(g) == seat && self.matches_filter_static(g, filter, seat)
        });
        in_hand.chain(on_battlefield).map(|g| g.id).collect()
    }

    pub(crate) fn apply_choose_behold(
        &mut self,
        choice: Option<GroupId>,
    ) -> Result<DecisionOutcome, DecisionError> {
        let Some(DecisionRequest::ChooseBehold { seat, options, .. }) =
            self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "No behold choice is pending".into(),
            ));
        };
        if let Some(id) = choice {
            if !options.contains(&id) {
                return Err(DecisionError::InvalidDecision(
                    "That cannot be beheld".into(),
                ));
            }
            if let Some(ObjectKind::Card(card_id)) = self.players[seat]
                .hand
                .find(id)
                .map(|g| g.state.kind.clone())
            {
                self.log_events.push(LogEvent::Reveal { seat, card_id });
            }
        }
        if let Some(pending) = self.pending_cast.as_mut() {
            pending.behold = Some(choice);
        }
        let outcome = self.advance_cast(seat)?;
        self.decision_log.push(Decision::ChooseBehold { choice });
        Ok(outcome)
    }
}
