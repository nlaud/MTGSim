use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    pub(crate) fn action_monstrosity(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Monstrosity { count } = eff else {
            return;
        };
        let source = context.source_permanent();
        let Some((holder, already_monstrous)) = self
            .battlefield
            .find(source)
            .map(|g| (self.effective_controller(g), g.state.monstrous))
        else {
            return;
        };
        if already_monstrous {
            return;
        }
        let raw_amount = self.eval_amount(count, context);
        let amount =
            &raw_amount * &Qty::from(self.counters_put_factor(controller, CounterKind::P1P1));
        let source = self
            .modify_battlefield_state(source, &Qty::ONE, |state| state.monstrous = true)
            .unwrap_or(source);
        if amount > Qty::ZERO {
            self.apply_and_execute_event(PendingEvent::PutCounters {
                object: source,
                controller: holder,
                counter: CounterKind::P1P1,
                count: amount,
                qty: Qty::ONE,
            });
        }
        self.bump_characteristics_generation();
        self.game_events.push(GameEvent {
            kind: GameEventKind::BecomesMonstrous {
                object: source,
                amount: raw_amount,
            },
            qty: Qty::ONE,
        });
    }
}
