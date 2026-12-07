//! Exile (rule 701.13).

use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult, StepResultItem};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::ObjRef;

impl Game {
    pub(crate) fn action_exile(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let (target, face_down) = match eff {
            Effect::Exile { target } => (target, false),
            Effect::ExileFaceDown { target } => (target, true),
            _ => return,
        };
        let followed = matches!(target, Affected::Ref(ObjRef::Triggering))
            && self.exile_triggering_object_from_its_new_zone(context, step_res);
        let affected = if followed {
            Vec::new()
        } else {
            self.get_affected_groups(target, controller, context)
        };
        for (gid, qty, state) in affected {
            self.record_battlefield_lki(gid, state.clone());
            let snapshot = ObjectSnapshot {
                old_group_id: gid,
                state: state.clone(),
                zone: ZoneId::Battlefield,
                types: self.types_in_play(gid),
            };
            step_res.objects.push(StepResultItem {
                group_id: gid,
                qty: qty.clone(),
                snapshot,
            });

            // The same zone change as any other move (rule 400.7): replacement effects
            // apply, leaves-the-battlefield triggers see it, and the card is front face
            // up in exile.
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                object: gid,
                from: ZoneId::Battlefield,
                to: ZoneId::Exile,
                qty: qty.clone(),
            });
            self.mark_exiled(gid, &qty, face_down, context.source_permanent());
        }
    }

    /// Marks the card that an exile effect just put in the exile zone: face down when the
    /// effect says so (rule 406.3), and linked to the permanent whose ability exiled it
    /// (rule 406.6). The marked card sits in a group of its own.
    fn mark_exiled(&mut self, old: GroupId, qty: &Qty, face_down: bool, source: GroupId) {
        let linked = self.battlefield.find(source).is_some();
        if !face_down && !linked {
            return;
        }
        let Some((ZoneId::Exile, landed)) = self.lki.moved_to(old) else {
            return;
        };
        let split_id = self.gen_group_id();
        let Some(mut group) = self.exile.split_off(landed, qty, split_id) else {
            return;
        };
        group.state.face_down = face_down;
        group.state.exiled_with = linked.then_some(source);
        let id = group.id;
        let placed = self.exile.insert(group.state, group.qty, true, id);
        self.lki.record_move(old, ZoneId::Exile, placed);
    }
}
