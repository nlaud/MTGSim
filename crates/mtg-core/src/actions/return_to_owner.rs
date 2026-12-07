//! Returning permanents to their owners: to a hand, or to the top of a library.

use crate::game::Game;
use crate::resolution::{ResolutionContext, StepResult, StepResultItem};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::effect::Effect;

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
}
