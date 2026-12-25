use crate::combat::AttackTarget;
use crate::game::Game;
use crate::object::{GroupId, ObjectKind, ObjectState, TargetChoice};
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::effect::Affected;
use mtg_ir::obj_ref::ObjRef;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ReferenceKind {
    Attachment,
    Holder,
    Creator,
    ExileLink,
    Shield,
    Granter,
    StackTarget,
    GrantedTrigger,
    EarthbendWatch,
    DelayedTrigger,
    Assimilator,
    Ghost,
    Attacked,
}

impl Game {
    pub fn held_references(&self) -> Vec<(ReferenceKind, GroupId)> {
        let mut held = Vec::new();
        let phased_out = self.phased_out.iter().map(|p| &p.group);
        for g in self.battlefield.groups.iter().chain(phased_out) {
            if let Some(host) = g.state.attached_to {
                held.push((ReferenceKind::Attachment, host));
            }
            if let Some(creator) = g.state.put_with {
                held.push((ReferenceKind::Creator, creator));
            }
            if let Some(assimilator) = g.state.assimilated_with {
                held.push((ReferenceKind::Assimilator, assimilator));
            }
            held.extend(
                g.state
                    .haunted_by
                    .iter()
                    .map(|ghost| (ReferenceKind::Ghost, *ghost)),
            );
            if self.shield_watches(g.id) {
                held.push((ReferenceKind::Shield, g.id));
            }
        }
        for g in &self.exile.groups {
            if let Some(holder) = g.state.held_by {
                held.push((ReferenceKind::Holder, holder));
            }
            if let Some(link) = g.state.exiled_with {
                held.push((ReferenceKind::ExileLink, link.source));
                held.extend(link.grant.map(|grant| (ReferenceKind::ExileLink, grant)));
            }
        }
        held.extend(
            self.phased_out
                .iter()
                .filter_map(|p| Some((ReferenceKind::Holder, p.until_leaves?))),
        );
        for (_, link) in &self.replacement_exiles {
            held.push((ReferenceKind::ExileLink, link.source));
            held.extend(link.grant.map(|grant| (ReferenceKind::ExileLink, grant)));
        }
        held.extend(
            self.lasting_granters()
                .into_iter()
                .map(|granter| (ReferenceKind::Granter, granter)),
        );
        for run in self.stack.iter_top_to_bottom() {
            let own = match &run.state.kind {
                ObjectKind::Ability(ability) => ability.targets.as_slice(),
                _ => &[],
            };
            for target in run.state.targets.iter().chain(own) {
                if let TargetChoice::Object(id) = target {
                    held.push((ReferenceKind::StackTarget, *id));
                }
            }
        }
        held.extend(
            self.granted_triggers
                .iter()
                .map(|trigger| (ReferenceKind::GrantedTrigger, trigger.target)),
        );
        held.extend(
            self.earthbend_watches
                .iter()
                .map(|watch| (ReferenceKind::EarthbendWatch, watch.object)),
        );
        held.extend(self.delayed_triggers.iter().filter_map(|trigger| {
            let object = trigger.object.as_ref()?;
            Some((ReferenceKind::DelayedTrigger, object.old_group_id))
        }));
        held.extend(
            self.attacks
                .iter()
                .filter_map(|attack| match attack.target {
                    AttackTarget::Player(_) => None,
                    AttackTarget::Planeswalker(id) | AttackTarget::Battle(id) => {
                        Some((ReferenceKind::Attacked, id))
                    }
                }),
        );
        held
    }

    pub(crate) fn held_groups(&self) -> HashSet<GroupId> {
        self.held_references()
            .into_iter()
            .map(|(_, id)| id)
            .collect()
    }

    pub(crate) fn pinned_triggering_object(
        &mut self,
        context: &ResolutionContext,
    ) -> Option<Box<ObjectSnapshot>> {
        let id = context
            .trigger_context
            .as_ref()?
            .triggering_object
            .as_ref()?
            .old_group_id;
        self.battlefield.find(id)?;
        let pinned = self.hold_one(id);
        self.snapshot_object(pinned, ZoneId::Battlefield)
            .map(Box::new)
    }

    pub(crate) fn modify_exiled(
        &mut self,
        id: GroupId,
        qty: &Qty,
        mutate: impl FnOnce(&mut ObjectState),
    ) {
        let split = self.gen_group_id();
        let Some(mut group) = self.exile.split_off(id, qty, split) else {
            return;
        };
        mutate(&mut group.state);
        self.exile.insert_group(group, crate::PilePin::Unpinned);
    }

    pub(crate) fn referred_object(
        &self,
        target: &Affected,
        context: &ResolutionContext,
    ) -> Option<GroupId> {
        match target {
            Affected::Ref(ObjRef::Source) => Some(context.source_permanent()),
            Affected::Ref(ObjRef::Triggering) => context
                .trigger_context
                .as_ref()
                .and_then(|tc| tc.triggering_object.as_ref())
                .map(|snap| snap.old_group_id),
            Affected::Target(_) => context.current_targets.first().and_then(|t| match t {
                TargetChoice::Object(gid) => Some(*gid),
                TargetChoice::Player(_) | TargetChoice::Skipped => None,
            }),
            _ => None,
        }
    }

    pub(crate) fn hold_one(&mut self, id: GroupId) -> GroupId {
        self.split_and_pin_one(ZoneId::Battlefield, id)
            .unwrap_or(id)
    }

    pub(crate) fn hold_pile(&mut self, id: GroupId) -> GroupId {
        if let Some(group) = self.battlefield.find_mut(id) {
            group.pinned = true;
        }
        id
    }

    pub(crate) fn hold_targets(&mut self, targets: Vec<TargetChoice>) -> Vec<TargetChoice> {
        targets
            .into_iter()
            .map(|target| match target {
                TargetChoice::Object(id) => {
                    let held = self.hold_one(id);
                    if held != id {
                        self.pay_with_target_that_left(id, held);
                    }
                    TargetChoice::Object(held)
                }
                other => other,
            })
            .collect()
    }
}
