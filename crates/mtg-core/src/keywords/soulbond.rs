use crate::decision::{DecisionRequest, PermanentPickPurpose};
use crate::events::TriggerContext;
use crate::game::Game;
use crate::object::{Group, GroupId, Paired};
use crate::qty::Qty;
use crate::resolution::{PendingResolutionChoice, ResolutionContext};
use crate::zone::ZoneId;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::keyword::SoulbondPartner;

use mtg_ir::trigger::{Condition, EventPattern, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn triggers() -> Vec<TriggeredAbility> {
    let another = Filter::And(vec![
        Filter::HasType(CardType::Creature),
        Filter::Controller(TargetController::You),
        Filter::Not(Box::new(Filter::SelfRef)),
    ]);
    let trigger = |filter, partner| TriggeredAbility {
        optional: true,
        intervening_if: Some(Condition::CanPair(partner)),
        ..super::event_trigger(
            EventPattern::ZoneChange {
                filter,
                from: None,
                to: Some(ZoneKind::Battlefield),
            },
            vec![Effect::Pair(partner)],
        )
    };
    vec![
        trigger(Filter::SelfRef, SoulbondPartner::Chosen),
        trigger(another, SoulbondPartner::Entering),
    ]
}

fn entering(ctx: &TriggerContext) -> Option<GroupId> {
    Some(ctx.triggering_object.as_ref()?.old_group_id)
}

impl Game {
    fn stays_paired(&self, group: &Group, seat: usize) -> bool {
        self.effective_controller(group) == seat
            && self.with_characteristics(group, |c| c.card_types.contains(&CardType::Creature))
    }

    fn unpaired_creature(&self, id: GroupId, seat: usize) -> Option<&Group> {
        self.battlefield
            .find(id)
            .filter(|group| group.state.paired.is_none() && self.stays_paired(group, seat))
    }

    fn soulbond_partners(&self, id: GroupId, seat: usize) -> Vec<GroupId> {
        if self.unpaired_creature(id, seat).is_none() {
            return Vec::new();
        }
        self.battlefield
            .groups
            .iter()
            .filter(|group| group.id != id || group.qty > Qty::ONE)
            .filter(|group| self.unpaired_creature(group.id, seat).is_some())
            .map(|group| group.id)
            .collect()
    }

    pub(crate) fn can_pair(
        &self,
        id: GroupId,
        partner: SoulbondPartner,
        seat: usize,
        ctx: &TriggerContext,
    ) -> bool {
        let partners = self.soulbond_partners(id, seat);
        match partner {
            SoulbondPartner::Chosen => !partners.is_empty(),
            SoulbondPartner::Entering => {
                entering(ctx).is_some_and(|entered| partners.contains(&entered))
            }
        }
    }

    pub(crate) fn pair_by_soulbond(
        &mut self,
        partner: SoulbondPartner,
        seat: usize,
        context: &mut ResolutionContext,
    ) {
        let id = context.source_permanent();
        let mut partners = self.soulbond_partners(id, seat);
        if partner == SoulbondPartner::Entering {
            let entered = context.trigger_context.as_ref().and_then(entering);
            partners.retain(|partner| Some(*partner) == entered);
        }
        match partners.as_slice() {
            [] => {}
            [only] => self.pair_creatures(id, *only, seat),
            _ => {
                let asker = self.stack_group_asker(context.source);
                context.pending = Some(PendingResolutionChoice::Soulbond { seat });
                self.pending_request = Some(DecisionRequest::ChoosePermanent {
                    seat,
                    purpose: PermanentPickPurpose::Soulbond,
                    options: partners,
                    cancellable: false,
                    source_name: asker.source_name,
                    text: asker.text,
                });
            }
        }
    }

    pub(crate) fn pair_creatures(&mut self, one: GroupId, other: GroupId, seat: usize) {
        let Some(one) = self.split_and_pin_one(ZoneId::Battlefield, one) else {
            return;
        };
        let Some(other) = self.split_and_pin_one(ZoneId::Battlefield, other) else {
            return;
        };
        let number = self.first_free_pair_number();
        for (id, with) in [(one, other), (other, one)] {
            if let Some(group) = self.battlefield.find_mut(id) {
                group.state.paired = Some(Paired { with, seat, number });
            }
        }
        self.bump_characteristics_generation();
    }

    fn first_free_pair_number(&self) -> u32 {
        let taken: std::collections::HashSet<u32> = self
            .battlefield
            .groups
            .iter()
            .filter_map(|group| Some(group.state.paired?.number))
            .collect();
        (0..=taken.len() as u32)
            .find(|number| !taken.contains(number))
            .unwrap_or_default()
    }

    pub(crate) fn end_broken_pairs(&mut self) {
        let broken: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|group| {
                group.state.paired.is_some_and(|pair| {
                    let partner = self.battlefield.find(pair.with);
                    !self.stays_paired(group, pair.seat)
                        || !partner.is_some_and(|partner| self.stays_paired(partner, pair.seat))
                })
            })
            .map(|group| group.id)
            .collect();
        for id in &broken {
            if let Some(group) = self.battlefield.find_mut(*id) {
                group.state.paired = None;
            }
        }
        if !broken.is_empty() {
            self.bump_characteristics_generation();
        }
    }
}
