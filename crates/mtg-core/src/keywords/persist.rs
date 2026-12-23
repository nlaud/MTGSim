use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::{CounterKind, ObjRef};
use mtg_ir::trigger::{Condition, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn trigger(counter: CounterKind) -> TriggeredAbility {
    let had_the_counter = Condition::HasCounter {
        target: ObjRef::Source,
        counter,
    };
    TriggeredAbility {
        intervening_if: Some(Condition::Not(Box::new(had_the_counter))),
        ..super::dies(vec![Effect::ReturnSource {
            from: ZoneKind::Graveyard,
            to: ZoneKind::Battlefield,
            with_counter: Some(counter),
            under_owner: true,
        }])
    }
}
