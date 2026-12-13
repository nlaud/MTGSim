//! An ability that one object grants to another and that names the granting object (rule 201.5a).
//!
//! The name means exactly the object that granted the ability.
//! The ability follows that object to another public zone only when the ability itself moves it,
//! so a move by anything else leaves the name meaning an object that is gone, of which only the
//! last known information remains.

use crate::game::Game;
use crate::object::{Group, GroupId, ObjectState};
use crate::zone::ZoneId;
use mtg_ir::Ability;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Granter {
    pub group: GroupId,
    pub zone: ZoneId,
}

pub(crate) fn names_granter(ability: &impl std::fmt::Debug) -> bool {
    let text = format!("{ability:?}");
    text.contains("Granter") || text.contains("Exile")
}

impl Game {
    pub(crate) fn granter_of_source(&self, source: GroupId) -> Granter {
        let zone = if self.stack.find(source).is_some() {
            ZoneId::Stack
        } else if self.command.find(source).is_some() {
            ZoneId::Command
        } else {
            ZoneId::Battlefield
        };
        Granter {
            group: source,
            zone,
        }
    }

    pub(crate) fn bind_granter(
        &mut self,
        granter: Option<Granter>,
        ability: &impl std::fmt::Debug,
    ) -> Option<Granter> {
        let mut granter = granter.filter(|_| names_granter(ability))?;
        if granter.zone == ZoneId::Battlefield
            && let Some(pinned) = self.pin(ZoneId::Battlefield, granter.group)
        {
            granter.group = pinned;
        }
        Some(granter)
    }

    pub(crate) fn granter_object(&self, granter: Granter) -> Option<&Group> {
        let id = granter.group;
        match granter.zone {
            ZoneId::Battlefield => self.battlefield.find(id),
            ZoneId::Stack => self.stack.find(id),
            ZoneId::Exile => self.exile.find(id),
            ZoneId::Command => self.command.find(id),
            ZoneId::Graveyard(seat) => self.players.get(seat).and_then(|p| p.graveyard.find(id)),
            ZoneId::Hand(_) | ZoneId::Library(_) => None,
        }
    }

    pub(crate) fn granter_permanent(&self, granter: Option<Granter>) -> Option<GroupId> {
        granter
            .filter(|g| g.zone == ZoneId::Battlefield && self.battlefield.find(g.group).is_some())
            .map(|g| g.group)
    }

    pub(crate) fn granter_state(&self, granter: Granter) -> Option<ObjectState> {
        match self.granter_object(granter) {
            Some(group) if granter.zone == ZoneId::Battlefield => Some(self.state_in_play(group)),
            Some(group) => Some(group.state.clone()),
            None => self.lki.get(granter.group).map(|snap| snap.state.clone()),
        }
    }

    pub(crate) fn granter_move_mark(&self, granter: Option<Granter>) -> Option<(ZoneId, GroupId)> {
        granter.and_then(|g| self.lki.moved_to(g.group))
    }

    pub(crate) fn follow_granter(
        &self,
        granter: &mut Option<Granter>,
        mark: Option<(ZoneId, GroupId)>,
    ) {
        let moved = self.granter_move_mark(*granter);
        if moved != mark
            && let Some((zone, group)) = moved
        {
            *granter = Some(Granter { group, zone });
        }
    }

    pub(crate) fn can_sacrifice_granter(&self, seat: usize, source: Option<GroupId>) -> bool {
        source
            .and_then(|id| self.battlefield.find(id))
            .is_some_and(|g| self.effective_controller(g) == seat)
    }

    pub(crate) fn lasting_granters(&self) -> HashSet<GroupId> {
        use mtg_ir::ContinuousModification as Mod;
        let mut ids = HashSet::new();
        for rec in &self.continuous_effects {
            match &rec.modification {
                Mod::AddAbility(ability) if names_granter(ability) => {
                    ids.insert(rec.source);
                }
                Mod::Copy { values, .. } => {
                    ids.extend(values.granter.map(GroupId));
                }
                _ => {}
            }
        }
        ids.extend(
            self.granted_triggers
                .iter()
                .filter_map(|t| t.granter.map(|g| g.group)),
        );
        ids.extend(
            self.delayed_triggers
                .iter()
                .filter_map(|t| t.granter.map(|g| g.group)),
        );
        ids.extend(
            self.battlefield
                .groups
                .iter()
                .filter_map(|g| match &g.state.kind {
                    crate::object::ObjectKind::Token(token) => token.granter,
                    _ => None,
                }),
        );
        ids
    }

    pub(crate) fn ability_with_link(
        &self,
        group: &Group,
        index: usize,
    ) -> Option<(Ability, Option<GroupId>, Option<u64>)> {
        let chars = self.compute_characteristics(group);
        let granter = chars.ability_granter(index);
        let copy = chars.ability_copy(index);
        chars
            .abilities
            .into_iter()
            .nth(index)
            .map(|a| (a, granter, copy))
    }
}
