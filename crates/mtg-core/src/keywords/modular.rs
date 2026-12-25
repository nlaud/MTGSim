use mtg_ir::ability::StaticAbility;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{CounterKind, ObjProperty, ObjRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::TriggeredAbility;

pub(super) fn enters_with(count: Value) -> StaticAbility {
    super::counters_as_enters(CounterKind::P1P1, count)
}

pub(super) fn trigger() -> TriggeredAbility {
    let artifact_creature = Filter::And(vec![
        Filter::HasType(CardType::Artifact),
        Filter::HasType(CardType::Creature),
    ]);
    TriggeredAbility {
        optional: true,
        ..super::dies(vec![Effect::PutCounters {
            target: Affected::Target(TargetSpec::single(TargetFilter::Permanent(
                artifact_creature,
            ))),
            counter: CounterKind::P1P1,
            count: Value::Property {
                of: ObjRef::Source,
                prop: ObjProperty::CounterCount(CounterKind::P1P1),
            },
        }])
    }
}
