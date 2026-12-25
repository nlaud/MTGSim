//! An ability that one object grants to another and that names the granting object (rule 201.5a).
//!
//! The name means exactly the object that granted the ability.
//! The ability follows that object to another public zone only when the ability itself moves it,
//! so a move by anything else leaves the name meaning an object that is gone, of which only the
//! last known information remains.

use crate::game::Game;
use crate::object::{Group, GroupId, ObjectState};
use crate::zone::ZoneId;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::mentions::{Variant, mentions};
use mtg_ir::replacement::AsEntersChoice;
use mtg_ir::trigger::{PlayerFilter, Trigger, TriggeredAbility};
use mtg_ir::{
    Ability, ContinuousModification, Filter, ObjProperty, ObjRef, OpeningHandAbility, PlayerRef,
    Value, ZoneKind,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Granter {
    pub group: GroupId,
    pub zone: ZoneId,
}

static NEEDS_GRANTER: LazyLock<Vec<Variant>> = LazyLock::new(|| {
    let anything = Affected::Ref(ObjRef::Source);
    vec![
        Variant::of(&ObjRef::Granter),
        Variant::of(&Cost::SacrificeGranter),
        Variant::of(&Effect::ReturnGranter {
            from: ZoneKind::Battlefield,
            to: ZoneKind::Battlefield,
        }),
        Variant::of(&ZoneKind::Exile),
        Variant::of(&Effect::Exile {
            target: anything.clone(),
            until: None,
        }),
        Variant::of(&Effect::ExileFaceDown { target: anything }),
        Variant::of(&Effect::ExileTopOfLibrary {
            count: Value::EventAmount,
            player: PlayerRef::You,
            face_down: false,
            look: false,
        }),
        Variant::of(&Effect::ReturnExiledWith {
            to: ZoneKind::Battlefield,
        }),
        Variant::of(&Effect::PlayExiled { suspended: false }),
        Variant::of(&Effect::MayCastExiled {
            object: ObjRef::Source,
        }),
        Variant::of(&Effect::CastExiled {
            object: ObjRef::Source,
            transformed: false,
            without_paying: false,
        }),
        Variant::of(&Effect::PutExiledToGraveyard {
            owner: PlayerFilter::Any,
        }),
        Variant::of(&Value::LinkedExiled(ObjProperty::Power)),
        Variant::of(&Cost::ExileSelfFromGraveyard),
        Variant::of(&Cost::MayExileFromGraveyard {
            filter: Filter::SelfRef,
            max: None,
        }),
        Variant::of(&AsEntersChoice::ExileFromGraveyard {
            filter: Filter::SelfRef,
        }),
        Variant::of(&ContinuousModification::CastFromFaceDownExile),
        Variant::of(&ContinuousModification::DelayedWhenCastFromFaceDownExile(
            Box::new(TriggeredAbility {
                trigger: Trigger::VenturedIntoRoom,
                effects: Vec::new(),
                optional: false,
                intervening_if: None,
                limit: None,
                functions_in: None,
            }),
        )),
        Variant::of(&OpeningHandAbility::MulliganExileAndDraw),
    ]
});

pub(crate) fn needs_granter(ability: &(impl Serialize + ?Sized)) -> bool {
    mentions(ability, &NEEDS_GRANTER)
}

impl Game {
    pub(crate) fn granter_of_source(&self, source: GroupId) -> Granter {
        let zone = if self.stack.find(source).is_some() {
            ZoneId::Stack
        } else if self.exile.find(source).is_some() {
            ZoneId::Exile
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

    pub(crate) fn pin_granter_if_needed(
        &mut self,
        granter: Option<Granter>,
        ability: &(impl Serialize + ?Sized),
    ) -> Option<Granter> {
        let mut granter = granter.filter(|_| needs_granter(ability))?;
        if granter.zone == ZoneId::Battlefield
            && let Some(pinned) = self.split_and_pin_one(ZoneId::Battlefield, granter.group)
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

    /// The object the source of the context is attached to: none when it is not attached, or
    /// when it is no longer on the battlefield and was not attached when it left.
    pub(crate) fn object_named(
        &self,
        named: &mtg_ir::obj_ref::ObjRef,
        context: &crate::resolution::ResolutionContext,
    ) -> Option<GroupId> {
        use mtg_ir::obj_ref::ObjRef;
        match named {
            ObjRef::Target(slot) => match context.target_at(*slot)? {
                crate::object::TargetChoice::Object(chosen) => Some(*chosen),
                _ => None,
            },
            ObjRef::Source => Some(context.source_permanent()),
            ObjRef::Result(_) | ObjRef::ActedOn(_) => context
                .result_objects(named)
                .first()
                .map(|item| item.group_id),
            ObjRef::Triggering => context
                .trigger_context
                .as_ref()?
                .triggering_object
                .as_ref()
                .map(|snapshot| snapshot.old_group_id),
            ObjRef::AttachedTo => self.attached_object(context),
            ObjRef::Granter => self.granter_permanent(context.granter),
        }
    }

    pub(crate) fn attached_object(
        &self,
        context: &crate::resolution::ResolutionContext,
    ) -> Option<GroupId> {
        self.battlefield
            .find(context.source_permanent())
            .map(|g| g.state.attached_to)
            .or_else(|| {
                context
                    .source_snapshot
                    .as_ref()
                    .map(|snap| snap.state.attached_to)
            })
            .flatten()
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

    fn granter_last_move(&self, granter: Option<Granter>) -> Option<(ZoneId, GroupId)> {
        granter.and_then(|g| self.lki.moved_to(g.group))
    }

    pub(crate) fn where_act_moved_granter(
        &mut self,
        granter: Option<Granter>,
        act: impl FnOnce(&mut Self),
    ) -> Option<Granter> {
        let before = self.granter_last_move(granter);
        act(self);
        let after = self.granter_last_move(granter);
        after
            .filter(|_| after != before)
            .map(|(zone, group)| Granter { group, zone })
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
            if rec.lasts_while_controlled() {
                ids.insert(rec.source);
            }
            match &rec.modification {
                Mod::AddAbility(ability) if needs_granter(ability) => {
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
        chars
            .abilities
            .get(index)
            .map(|entry| (entry.ability.clone(), entry.granter, entry.copy_link))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ability_needs_its_granter_when_it_names_it_or_links_exiled_cards() {
        let names = vec![Effect::ReturnGranter {
            from: ZoneKind::Battlefield,
            to: ZoneKind::Graveyard,
        }];
        let links = vec![Effect::ReturnExiledWith {
            to: ZoneKind::Battlefield,
        }];
        let neither = vec![Effect::Draw {
            count: Value::EventAmount,
            player: PlayerRef::You,
        }];
        assert!(needs_granter(&names));
        assert!(needs_granter(&links));
        assert!(!needs_granter(&neither));
    }
}
