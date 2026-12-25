use crate::game::Game;
use crate::object::{GroupId, ObjectState, TargetChoice};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::CounterKind;

impl Game {
    pub(crate) fn action_assimilate(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let Effect::Assimilate { target } = eff else {
            return;
        };
        let mut affected = self.get_affected_groups(target, controller, context);
        if affected.is_empty() {
            affected.extend(self.assimilated_cards(target, context));
        }
        let assimilator = self
            .battlefield
            .find(context.source_permanent())
            .map(|g| g.id)
            .map(|id| self.hold_one(id));
        for (gid, qty, state) in affected {
            let Some(from) = self.zone_of(gid) else {
                continue;
            };
            let target_perm = if from == ZoneId::Battlefield {
                let Some(pinned) = self.split_and_pin_one(ZoneId::Battlefield, gid) else {
                    continue;
                };
                self.apply_effect_to_objects(
                    &[pinned],
                    ContinuousModification::ChangeController(controller),
                    EffectDuration::Indefinite,
                    context.source,
                    controller,
                );
                pinned
            } else {
                self.apply_and_execute_event(PendingEvent::ZoneChange {
                    under: Some(controller),
                    object: gid,
                    from,
                    to: ZoneId::Battlefield,
                    qty: qty.clone(),
                });
                let Some((ZoneId::Battlefield, landed)) = self.lki.moved_to(gid) else {
                    continue;
                };
                landed
            };
            self.apply_borg_traits(target_perm, context.source, controller);
            self.modify_battlefield_state(target_perm, &Qty::ONE, |s| {
                s.assimilated_with = assimilator;
            });
            self.apply_and_execute_event(PendingEvent::PutCounters {
                object: target_perm,
                controller,
                counter: CounterKind::P1P1,
                count: Qty::from(self.counters_put_factor(controller, CounterKind::P1P1)),
                qty: Qty::ONE,
            });
            step_res.objects.push(crate::resolution::StepResultItem {
                group_id: target_perm,
                qty: Qty::ONE,
                snapshot: crate::zone::ObjectSnapshot {
                    old_group_id: gid,
                    state,
                    zone: from,
                    types: None,
                },
            });
        }
    }

    fn assimilated_cards(
        &self,
        target: &Affected,
        context: &ResolutionContext,
    ) -> Vec<(GroupId, Qty, ObjectState)> {
        let ids: Vec<GroupId> = match target {
            Affected::Target(_) => context
                .current_targets
                .iter()
                .filter_map(|t| match t {
                    TargetChoice::Object(id) => Some(*id),
                    TargetChoice::Player(_) | TargetChoice::Skipped => None,
                })
                .collect(),
            Affected::Ref(obj_ref) => context
                .result_objects(obj_ref)
                .iter()
                .map(|item| {
                    self.lki
                        .moved_to(item.group_id)
                        .map_or(item.group_id, |moved| moved.1)
                })
                .collect(),
            _ => Vec::new(),
        };
        ids.into_iter()
            .filter_map(|id| {
                let group = self
                    .players
                    .iter()
                    .find_map(|p| p.graveyard.find(id).or_else(|| p.hand.find(id)))
                    .or_else(|| self.exile.find(id))?;
                Some((id, Qty::ONE, group.state.clone()))
            })
            .collect()
    }

    fn apply_borg_traits(&mut self, gid: GroupId, source: GroupId, controller: usize) {
        for modification in [
            ContinuousModification::SetCreatureType("Borg".to_string()),
            ContinuousModification::AddType(CardType::Artifact),
            ContinuousModification::AddType(CardType::Creature),
        ] {
            self.apply_effect_to_objects(
                &[gid],
                modification,
                EffectDuration::Indefinite,
                source,
                controller,
            );
        }
    }
}
