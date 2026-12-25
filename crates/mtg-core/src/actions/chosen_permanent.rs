use crate::decision::{DecisionRequest, PermanentPickPurpose};
use crate::game::Game;
use crate::object::GroupId;

use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResultItem};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::effect::{Affected, Effect};

fn purpose_of(effect: &Effect) -> PermanentPickPurpose {
    match effect {
        Effect::ReturnToHand { .. } => PermanentPickPurpose::ReturnToHand { count: 1 },
        Effect::PutCounters { .. } => PermanentPickPurpose::PutCounters,
        Effect::Exile { .. } => PermanentPickPurpose::Exile,
        _ => PermanentPickPurpose::Affect,
    }
}

impl Game {
    pub(crate) fn asks_which_permanent(
        &mut self,
        effect: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) -> bool {
        let Some(Affected::Chosen(filter)) = effect.affected() else {
            return false;
        };
        if context.chosen_permanent.is_some() {
            return false;
        }
        let matching = Affected::Filtered(filter.clone());
        let options: Vec<GroupId> = self
            .get_affected_groups(&matching, controller, context)
            .into_iter()
            .map(|(id, _, _)| id)
            .collect();
        if let [] | [_] = options[..] {
            context.chosen_permanent = options
                .first()
                .and_then(|only| self.split_and_pin_one(ZoneId::Battlefield, *only));
            return false;
        }
        let asker = self.stack_group_asker(context.source);
        context.pending = Some(PendingResolutionChoice::Affect(Box::new(effect.clone())));
        self.pending_request = Some(DecisionRequest::ChoosePermanent {
            seat: controller,
            purpose: purpose_of(effect),
            options,
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
        });
        true
    }

    /// Two piles that become equal halfway through an effect must not merge: the rest of the
    /// effect names each of them.
    pub(crate) fn pin_piles(&mut self, piles: &[StepResultItem]) {
        for pile in piles {
            if let Some(group) = self.battlefield.find_mut(pile.group_id) {
                group.pinned = true;
            }
        }
    }

    pub(crate) fn permanents_acted_on(
        &self,
        effect: &Effect,
        controller: usize,
        context: &ResolutionContext,
    ) -> Vec<StepResultItem> {
        let Some(affected) = effect.affected() else {
            return Vec::new();
        };
        self.get_affected_groups(affected, controller, context)
            .into_iter()
            .filter(|(id, _, _)| self.battlefield.find(*id).is_some())
            .map(|(id, qty, state)| StepResultItem {
                group_id: id,
                qty,
                snapshot: ObjectSnapshot {
                    old_group_id: id,
                    state,
                    zone: ZoneId::Battlefield,
                    types: None,
                },
            })
            .collect()
    }
}
