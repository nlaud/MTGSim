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
        let (target, until, face_down) = match eff {
            Effect::Exile { target, until } => (target, until.as_ref(), false),
            Effect::ExileFaceDown { target } => (target, None, true),
            _ => return,
        };
        // Rules 610.3a and 610.3b: if the event the exile waits for already happened, the
        // object is not exiled at all.
        if until.is_some() {
            if self.battlefield.find(context.source_permanent()).is_none() {
                return;
            }
            // The holder is pinned so that it stays one object when identical permanents
            // merge into one group.
            let holder = context.source_permanent();
            self.exile_hold = self.pin(ZoneId::Battlefield, holder).or(Some(holder));
        }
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
        self.exile_hold = None;
    }

    /// Returns the cards that an "exile until ~ leaves the battlefield" effect holds, once
    /// the permanent that held them is gone. They return under their owner's control, all at
    /// once (rules 610.3, 610.3c, 610.3d).
    pub(crate) fn release_held_exiles(&mut self) {
        let released: Vec<_> = self
            .exile
            .groups
            .iter()
            .filter(|g| {
                g.state
                    .held_by
                    .is_some_and(|holder| self.battlefield.find(holder).is_none())
            })
            .map(|g| (g.id, g.qty.clone()))
            .collect();
        for (object, qty) in released {
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                object,
                from: ZoneId::Exile,
                to: ZoneId::Battlefield,
                qty,
            });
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
