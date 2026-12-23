use crate::qty::Qty;
use mtg_ir::ability::StaticAbility;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{CounterKind, ObjRef, Value};
use mtg_ir::trigger::{Condition, EventPattern, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn enters_with(count: Value) -> StaticAbility {
    super::counters_as_enters(CounterKind::P1P1, count)
}

pub(super) fn trigger() -> TriggeredAbility {
    let another_creature = Filter::And(vec![
        Filter::HasType(CardType::Creature),
        Filter::Not(Box::new(Filter::SelfRef)),
    ]);
    TriggeredAbility {
        optional: true,
        intervening_if: Some(Condition::HasCounter {
            target: ObjRef::Source,
            counter: CounterKind::P1P1,
        }),
        ..super::event_trigger(
            EventPattern::ZoneChange {
                filter: another_creature,
                from: None,
                to: Some(ZoneKind::Battlefield),
            },
            vec![Effect::MoveCounters {
                from: Affected::Ref(ObjRef::Source),
                to: Affected::Ref(ObjRef::Triggering),
                counter: CounterKind::P1P1,
                count: Value::Fixed(Qty::ONE),
            }],
        )
    }
}
