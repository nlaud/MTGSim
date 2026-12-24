use crate::qty::Qty;
use mtg_ir::ability::StaticAbility;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{CounterKind, ObjRef, Value};
use mtg_ir::trigger::{Condition, EventPattern, TriggeredAbility};

pub(super) fn enters_with(count: Value) -> StaticAbility {
    super::counters_as_enters(CounterKind::Time, count)
}

pub(super) fn triggers() -> Vec<TriggeredAbility> {
    vec![
        loses_a_time_counter_at_upkeep(),
        when_last_time_counter_is_removed(vec![Effect::Sacrifice {
            target: Affected::Ref(ObjRef::Source),
            by_its_controller: false,
        }]),
    ]
}

pub(super) fn loses_a_time_counter_at_upkeep() -> TriggeredAbility {
    super::at_your_upkeep(
        vec![Effect::RemoveCounters {
            target: Affected::Ref(ObjRef::Source),
            counter: CounterKind::Time,
            count: Value::Fixed(Qty::ONE),
        }],
        Some(Condition::HasCounter {
            target: ObjRef::Source,
            counter: CounterKind::Time,
        }),
    )
}

pub(super) fn when_last_time_counter_is_removed(effects: Vec<Effect>) -> TriggeredAbility {
    super::event_trigger(
        EventPattern::CounterRemoved {
            filter: Filter::SelfRef,
            counter: Some(CounterKind::Time),
            last: true,
            in_exile: false,
        },
        effects,
    )
}
