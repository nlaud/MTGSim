//! Tap and untap (rule 701.26).

use crate::game::Game;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult, StepResultItem};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    pub(crate) fn action_tap_or_untap(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let (Effect::Tap { target } | Effect::Untap { target }) = eff else {
            return;
        };
        let tapped = matches!(eff, Effect::Tap { .. });
        let affected = self.get_affected_groups(target, controller, context);
        for (gid, qty, state) in affected {
            let snapshot = ObjectSnapshot {
                old_group_id: gid,
                state,
                zone: ZoneId::Battlefield,
                types: self.types_in_play(gid),
            };
            step_res.objects.push(StepResultItem {
                group_id: gid,
                qty,
                snapshot,
            });
            let tap_qty = step_res
                .objects
                .last()
                .map(|o| o.qty.clone())
                .unwrap_or(Qty::ONE);
            let _ = self.modify_battlefield_state(gid, &tap_qty, |state| {
                // A stun counter is removed instead of untapping (rule 122.1d).
                let stun = state.counters.get(&CounterKind::Stun).cloned();
                match stun {
                    Some(n) if !tapped && n > Qty::ZERO => {
                        let next = &n - &Qty::ONE;
                        if next.is_zero() {
                            state.counters.remove(&CounterKind::Stun);
                        } else {
                            state.counters.insert(CounterKind::Stun, next);
                        }
                    }
                    _ => state.tapped = tapped,
                }
            });
        }
    }
}
