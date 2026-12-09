//! Destroy (rule 701.8).

use crate::game::Game;
use crate::keywords::*;
use crate::resolution::{ResolutionContext, StepResult, StepResultItem};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_destroy(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let Effect::Destroy { target } = eff else {
            return;
        };
        let affected = self.get_affected_groups(target, controller, context);
        for (gid, qty, state) in affected {
            // An indestructible permanent can't be destroyed, so it isn't counted as
            // destroyed this way either (rule 702.12b).
            if is_indestructible(&self.keywords_of(&state)) {
                continue;
            }
            // A shield counter is removed instead of destroying the permanent.
            if self.consume_shield_counter(gid, &qty) {
                continue;
            }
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

            let owner = state.owner.0;
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                object: gid,
                from: ZoneId::Battlefield,
                to: ZoneId::Graveyard(owner),
                qty,
            });
        }
    }
}
