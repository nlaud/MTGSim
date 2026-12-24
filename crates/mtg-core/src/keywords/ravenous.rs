use crate::qty::Qty;
use mtg_ir::ability::StaticAbility;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{Cmp, CounterKind, ObjProperty, ObjRef, PlayerRef, Value};
use mtg_ir::trigger::{Condition, EventPattern, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

fn chosen_x() -> Value {
    Value::Property {
        of: ObjRef::Source,
        prop: ObjProperty::XValue,
    }
}

pub(super) fn enters_with() -> StaticAbility {
    super::counters_as_enters(CounterKind::P1P1, Value::X)
}

pub(super) fn trigger() -> TriggeredAbility {
    TriggeredAbility {
        intervening_if: Some(Condition::Compare {
            lhs: chosen_x(),
            cmp: Cmp::GreaterOrEqual,
            rhs: Value::Fixed(Qty::Small(5)),
        }),
        ..super::event_trigger(
            EventPattern::ZoneChange {
                filter: Filter::SelfRef,
                from: None,
                to: Some(ZoneKind::Battlefield),
            },
            vec![Effect::Draw {
                count: Value::Fixed(Qty::ONE),
                player: PlayerRef::You,
            }],
        )
    }
}
