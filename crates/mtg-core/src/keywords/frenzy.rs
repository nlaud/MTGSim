use crate::qty::Qty;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{ObjRef, Value};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};

pub(super) fn trigger(bonus: Value) -> TriggeredAbility {
    super::event_trigger(
        EventPattern::Unblocked {
            attacker: Filter::SelfRef,
        },
        vec![Effect::PumpByValue {
            affected: Affected::Ref(ObjRef::Source),
            power: bonus,
            toughness: Value::Fixed(Qty::ZERO),
        }],
    )
}
