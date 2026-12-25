use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{ObjRef, Value};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};

pub(super) fn trigger(bonus: Value) -> TriggeredAbility {
    let blocks_or_becomes_blocked = EventPattern::AnyOf(vec![
        EventPattern::Blocks {
            blocker: Filter::SelfRef,
            attacker: None,
        },
        EventPattern::BecomesBlocked {
            attacker: Filter::SelfRef,
            blocker: None,
            count: None,
        },
    ]);
    super::event_trigger(
        blocks_or_becomes_blocked,
        vec![Effect::PumpByValue {
            affected: Affected::Ref(ObjRef::Source),
            power: bonus.clone(),
            toughness: bonus,
        }],
    )
}
