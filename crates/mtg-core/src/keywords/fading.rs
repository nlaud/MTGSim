use crate::qty::Qty;
use mtg_ir::ability::StaticAbility;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::{CounterKind, ObjRef, Value};
use mtg_ir::trigger::{Condition, TriggeredAbility};

pub(super) fn enters_with(count: Value) -> StaticAbility {
    super::counters_as_enters(CounterKind::Fade, count)
}

pub(super) fn trigger() -> TriggeredAbility {
    let has_counter = Condition::HasCounter {
        target: ObjRef::Source,
        counter: CounterKind::Fade,
    };
    super::at_your_upkeep(
        vec![
            Effect::Conditional {
                condition: Condition::Not(Box::new(has_counter.clone())),
                effects: vec![Effect::Sacrifice {
                    target: Affected::Ref(ObjRef::Source),
                    by_its_controller: false,
                }],
            },
            Effect::Conditional {
                condition: has_counter,
                effects: vec![Effect::RemoveCounters {
                    target: Affected::Ref(ObjRef::Source),
                    counter: CounterKind::Fade,
                    count: Value::Fixed(Qty::ONE),
                }],
            },
        ],
        None,
    )
}
