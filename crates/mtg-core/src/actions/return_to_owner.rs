use crate::game::Game;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult, StepResultItem};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::ObjRef;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Whereabouts {
    NotLeftBattlefield,
    LeftBattlefield,
}

impl Game {
    pub(crate) fn action_return_to_owner(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let (target, to_library) = match eff {
            Effect::ReturnToHand { target } => (target, false),
            Effect::PutOnTopOfLibrary { target } => (target, true),
            _ => return,
        };
        if let Affected::Ref(object @ (ObjRef::Source | ObjRef::Triggering)) = target
            && self.return_from_new_zone(object, to_library, context, step_res)
                == Whereabouts::LeftBattlefield
        {
            return;
        }
        for (gid, qty, state) in self.get_affected_groups(target, controller, context) {
            let from = match self.zone_of(gid) {
                Some(ZoneId::Stack) => ZoneId::Stack,
                _ => ZoneId::Battlefield,
            };
            if from == ZoneId::Battlefield {
                self.record_battlefield_lki(gid, state.clone());
            }
            step_res.objects.push(StepResultItem {
                group_id: gid,
                qty: qty.clone(),
                snapshot: ObjectSnapshot {
                    old_group_id: gid,
                    state: state.clone(),
                    zone: from,
                    types: self.types_in_play(gid),
                },
            });
            let owner = state.owner.0;
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                under: None,
                object: gid,
                from,
                to: if to_library {
                    ZoneId::Library(owner)
                } else {
                    ZoneId::Hand(owner)
                },
                qty,
            });
        }
    }

    fn return_from_new_zone(
        &mut self,
        object: &ObjRef,
        to_library: bool,
        context: &ResolutionContext,
        step_res: &mut StepResult,
    ) -> Whereabouts {
        let snapshot = match object {
            ObjRef::Source => context.source_snapshot.as_ref(),
            _ => context
                .trigger_context
                .as_ref()
                .and_then(|tc| tc.triggering_object.as_deref()),
        };
        let Some(snapshot) = snapshot.filter(|s| s.zone == ZoneId::Battlefield).cloned() else {
            return Whereabouts::NotLeftBattlefield;
        };
        if self.battlefield.find(snapshot.old_group_id).is_some() {
            return Whereabouts::NotLeftBattlefield;
        }
        let Some((from, gid)) = self.lki.moved_to(snapshot.old_group_id) else {
            return Whereabouts::NotLeftBattlefield;
        };
        let is_there = |game: &Self| match from {
            ZoneId::Graveyard(seat) => game.players[seat].graveyard.find(gid).is_some(),
            ZoneId::Exile => game.exile.find(gid).is_some(),
            _ => false,
        };
        if !is_there(self) {
            return if from == ZoneId::Battlefield {
                Whereabouts::NotLeftBattlefield
            } else {
                Whereabouts::LeftBattlefield
            };
        }
        let owner = snapshot.state.owner.0;
        let left_battlefield_as = snapshot.old_group_id;
        let to = if to_library {
            ZoneId::Library(owner)
        } else {
            ZoneId::Hand(owner)
        };
        step_res.objects.push(StepResultItem {
            group_id: gid,
            qty: Qty::ONE,
            snapshot,
        });
        self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
            under: None,
            object: gid,
            from,
            to,
            qty: Qty::ONE,
        });
        for (from, part) in self.lki.other_parts_of(left_battlefield_as) {
            if matches!(from, ZoneId::Graveyard(_) | ZoneId::Exile)
                && self.held_off_battlefield(from, part).is_some()
            {
                self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                    under: None,
                    object: part,
                    from,
                    to,
                    qty: Qty::ONE,
                });
            }
        }
        if is_there(self) {
            self.lki.record_move(left_battlefield_as, from, gid);
        }
        Whereabouts::LeftBattlefield
    }
}
