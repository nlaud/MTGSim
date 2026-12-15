use crate::game::Game;
use crate::object::{GroupId, ObjectKind, TargetChoice};
use crate::zone::ZoneId;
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
}

impl Game {
    pub fn held_references(&self) -> Vec<(ReferenceKind, GroupId)> {
        let mut held = Vec::new();
        for g in &self.battlefield.groups {
            if let Some(host) = g.state.attached_to {
                held.push((ReferenceKind::Attachment, host));
            }
            if let Some(creator) = g.state.put_with {
                held.push((ReferenceKind::Creator, creator));
            }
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
        held
    }

    pub(crate) fn held_groups(&self) -> HashSet<GroupId> {
        self.held_references()
            .into_iter()
            .map(|(_, id)| id)
            .collect()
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
                TargetChoice::Object(id) => TargetChoice::Object(self.hold_one(id)),
                other => other,
            })
            .collect()
    }
}
