use crate::game::Game;
use crate::object::TargetChoice;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::obj_ref::{CounterKind, Value};

impl Game {
    pub(crate) fn back_up(
        &mut self,
        count: &Value,
        abilities: &[Ability],
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let Some(TargetChoice::Object(target)) = context.current_targets.first().copied() else {
            return;
        };
        let is_another = target != context.source_permanent();
        let Some(creature) = self.split_and_pin_one(ZoneId::Battlefield, target) else {
            return;
        };
        let Some(holder) = self
            .battlefield
            .find(creature)
            .map(|group| self.effective_controller(group))
        else {
            return;
        };
        let count = self.eval_context_value(count, context);
        if count > Qty::ZERO {
            let factor = Qty::from(self.counters_put_factor(controller, CounterKind::P1P1));
            self.apply_and_execute_event(PendingEvent::PutCounters {
                object: creature,
                controller: holder,
                counter: CounterKind::P1P1,
                count: &count * &factor,
                qty: Qty::ONE,
            });
        }
        if !is_another {
            return;
        }
        for ability in abilities {
            let gained = match ability {
                Ability::Keyword(keyword) => ContinuousModification::AddKeyword(*keyword),
                other => ContinuousModification::AddAbility(Box::new(other.clone())),
            };
            self.apply_effect_to_objects(
                &[creature],
                gained,
                EffectDuration::UntilEndOfTurn,
                context.source,
                controller,
            );
        }
    }
}
