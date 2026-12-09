//! Returning permanents to their owners: to a hand, or to the top of a library.

use crate::game::Game;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult, StepResultItem};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::ObjRef;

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
        {
            return;
        }
        for (gid, qty, state) in self.get_affected_groups(target, controller, context) {
            self.record_battlefield_lki(gid, state.clone());
            step_res.objects.push(StepResultItem {
                group_id: gid,
                qty: qty.clone(),
                snapshot: ObjectSnapshot {
                    old_group_id: gid,
                    state: state.clone(),
                    zone: ZoneId::Battlefield,
                    types: self.types_in_play(gid),
                },
            });
            let owner = state.owner.0;
            // The same zone change as any other move (rule 400.7), so a commander's owner may
            // send it to the command zone instead (rule 903.9b).
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                object: gid,
                from: ZoneId::Battlefield,
                to: if to_library {
                    ZoneId::Library(owner)
                } else {
                    ZoneId::Hand(owner)
                },
                qty,
            });
        }
    }

    /// Returns the object that the ability is about after it left the battlefield, as in "when
    /// this creature dies, return it to its owner's hand". The ability finds it in the public
    /// zone it went to, unless it moved again (rules 400.7 and 603.10a). Returns whether the
    /// object had left the battlefield.
    fn return_from_new_zone(
        &mut self,
        object: &ObjRef,
        to_library: bool,
        context: &ResolutionContext,
        step_res: &mut StepResult,
    ) -> bool {
        let snapshot = match object {
            ObjRef::Source => context.source_snapshot.as_ref(),
            _ => context
                .trigger_context
                .as_ref()
                .and_then(|tc| tc.triggering_object.as_deref()),
        };
        let Some(snapshot) = snapshot.filter(|s| s.zone == ZoneId::Battlefield).cloned() else {
            return false;
        };
        if self.battlefield.find(snapshot.old_group_id).is_some() {
            return false;
        }
        let Some((from, gid)) = self.lki.moved_to(snapshot.old_group_id) else {
            return false;
        };
        let is_there = |game: &Self| match from {
            ZoneId::Graveyard(seat) => game.players[seat].graveyard.find(gid).is_some(),
            ZoneId::Exile => game.exile.find(gid).is_some(),
            _ => false,
        };
        if !is_there(self) {
            return from != ZoneId::Battlefield;
        }
        let owner = snapshot.state.owner.0;
        let left_battlefield_as = snapshot.old_group_id;
        step_res.objects.push(StepResultItem {
            group_id: gid,
            qty: Qty::ONE,
            snapshot,
        });
        self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
            object: gid,
            from,
            to: if to_library {
                ZoneId::Library(owner)
            } else {
                ZoneId::Hand(owner)
            },
            qty: Qty::ONE,
        });
        // Each permanent of a pile that died has its own ability, which finds the next card.
        if is_there(self) {
            self.lki.record_move(left_battlefield_as, from, gid);
        }
        true
    }
}
