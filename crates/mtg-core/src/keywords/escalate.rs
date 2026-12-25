use crate::decision::DecisionRequest;
use crate::game::{Game, PendingCast};
use crate::tap_costs::costs_paid_together;
use mtg_ir::ability::Ability;
use mtg_ir::card_face::CardFace;
use mtg_ir::cost::Cost;
use mtg_ir::keyword::KeywordId;

fn escalate_cost(face: &CardFace) -> Vec<Cost> {
    face.abilities
        .iter()
        .filter_map(|ability| match ability {
            Ability::KeywordWith(keyword) if keyword.kind == KeywordId::Escalate => {
                Some(keyword.cost.clone())
            }
            _ => None,
        })
        .flatten()
        .collect()
}

pub(crate) fn costs_beyond_the_first(escalate: &[Cost], modes: usize) -> Vec<Cost> {
    costs_paid_together(
        std::iter::repeat_n(escalate, modes.saturating_sub(1))
            .flatten()
            .cloned()
            .collect(),
    )
}

impl Game {
    fn can_escalate_to(&self, pending: &PendingCast, cost: &[Cost], modes: usize) -> bool {
        let form = PendingCast {
            escalated: costs_beyond_the_first(cost, modes),
            ..pending.clone()
        };
        self.pending_spell_cost(&form, 0).is_some_and(|mana| {
            self.can_afford_pending(&form, &mana)
                && self.can_pay_queued_costs(
                    form.seat,
                    form.spell_group_id,
                    &form.chosen_queued_costs(),
                    &mana,
                )
        })
    }

    pub(crate) fn with_escalate(
        &self,
        mut request: DecisionRequest,
        pending: &PendingCast,
        face: &CardFace,
    ) -> DecisionRequest {
        let cost = escalate_cost(face);
        if let DecisionRequest::ChooseModes {
            min_modes,
            max_modes,
            escalate,
            ..
        } = &mut request
            && !cost.is_empty()
        {
            let least = (*min_modes).max(1);
            while *max_modes > least && !self.can_escalate_to(pending, &cost, *max_modes) {
                *max_modes -= 1;
            }
            *escalate = cost;
        }
        request
    }
}
