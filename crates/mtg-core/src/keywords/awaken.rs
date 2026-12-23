use crate::game::Game;
use crate::object::TargetChoice;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{CounterKind, Value};

impl Game {
    pub(crate) fn awaken(
        &mut self,
        count: &Value,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let Some(TargetChoice::Object(target)) = context.current_targets.first().copied() else {
            return;
        };
        let Some(land) = self.split_and_pin_one(ZoneId::Battlefield, target) else {
            return;
        };
        let Some(holder) = self
            .battlefield
            .find(land)
            .map(|group| self.effective_controller(group))
        else {
            return;
        };
        let count = self.eval_context_value(count, context);
        if count > Qty::ZERO {
            let factor = Qty::from(self.counters_put_factor(controller, CounterKind::P1P1));
            self.apply_and_execute_event(PendingEvent::PutCounters {
                object: land,
                controller: holder,
                counter: CounterKind::P1P1,
                count: &count * &factor,
                qty: Qty::ONE,
            });
        }
        for modification in [
            ContinuousModification::AddType(CardType::Creature),
            ContinuousModification::AddSubtype("Elemental".to_string()),
            ContinuousModification::SetPt {
                power: Value::Fixed(Qty::ZERO),
                toughness: Value::Fixed(Qty::ZERO),
            },
            ContinuousModification::AddKeyword(KeywordId::Haste),
        ] {
            self.apply_effect_to_objects(
                &[land],
                modification,
                EffectDuration::Indefinite,
                context.source,
                controller,
            );
        }
    }
}
