use crate::game::Game;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    pub(crate) fn action_adapt(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Adapt { count } = eff else {
            return;
        };
        let source = context.source_permanent();
        let Some((holder, has_p1p1)) = self.battlefield.find(source).map(|g| {
            (
                self.effective_controller(g),
                g.state
                    .counters
                    .get(&CounterKind::P1P1)
                    .is_some_and(|n| *n > Qty::ZERO),
            )
        }) else {
            return;
        };
        if has_p1p1 {
            return;
        }
        let amount = self.eval_context_value(count, context)
            * Qty::from(self.counters_put_factor(controller, CounterKind::P1P1));
        if amount <= Qty::ZERO {
            return;
        }
        self.apply_and_execute_event(PendingEvent::PutCounters {
            object: source,
            controller: holder,
            counter: CounterKind::P1P1,
            count: amount,
            qty: Qty::ONE,
        });
    }
}
