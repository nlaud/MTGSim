use crate::game::Game;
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
        let Effect::Destroy {
            target,
            cant_be_regenerated,
        } = eff
        else {
            return;
        };
        let mut affected = self.get_affected_groups(target, controller, context);
        self.umbra_wearers_first(&mut affected, |(gid, ..)| *gid);
        self.record_leaving_together(&affected);
        for (gid, qty, state) in affected {
            if self.survives_destruction(gid, &qty, !cant_be_regenerated) {
                continue;
            }
            let snapshot = ObjectSnapshot {
                old_group_id: gid,
                state: state.clone(),
                zone: ZoneId::Battlefield,
                types: self.lki.get(gid).and_then(|known| known.types.clone()),
            };
            step_res.objects.push(StepResultItem {
                group_id: gid,
                qty: qty.clone(),
                snapshot,
            });

            let owner = state.owner.0;
            self.apply_and_execute_event(crate::replacement::PendingEvent::ZoneChange {
                under: None,
                object: gid,
                from: ZoneId::Battlefield,
                to: ZoneId::Graveyard(owner),
                qty,
            });
        }
        self.release_held_replacements();
    }
}
