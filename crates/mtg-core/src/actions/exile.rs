//! Exile (rule 701.13).

use crate::game::Game;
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
        let Effect::Exile { target } = eff else {
            return;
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
                qty,
            });
        }
    }
}
