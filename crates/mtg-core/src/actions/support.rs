use crate::game::Game;
use crate::object::TargetChoice;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    pub(crate) fn action_support(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Support { .. } = eff else {
            return;
        };
        let count = Qty::from(self.counters_put_factor(controller, CounterKind::P1P1));
        let targets: Vec<_> = context
            .current_targets
            .iter()
            .filter_map(|t| match t {
                TargetChoice::Object(gid) => Some(*gid),
                TargetChoice::Player(_) | TargetChoice::Skipped => None,
            })
            .collect();
        for gid in targets {
            let Some(holder) = self
                .battlefield
                .find(gid)
                .map(|g| self.effective_controller(g))
            else {
                continue;
            };
            self.apply_and_execute_event(PendingEvent::PutCounters {
                object: gid,
                controller: holder,
                counter: CounterKind::P1P1,
                count: count.clone(),
                qty: Qty::ONE,
            });
        }
    }
}
