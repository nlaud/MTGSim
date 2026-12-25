use crate::qty::Qty;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn trigger() -> TriggeredAbility {
    super::event_trigger(
        EventPattern::ZoneChange {
            filter: Filter::SelfRef,
            from: None,
            to: Some(ZoneKind::Battlefield),
        },
        vec![Effect::CreateTokenCopyOfSource {
            count: Value::X,
            exceptions: vec![ContinuousModification::SetPt {
                power: Value::Fixed(Qty::ONE),
                toughness: Value::Fixed(Qty::ONE),
            }],
            player: PlayerRef::You,
        }],
    )
}
