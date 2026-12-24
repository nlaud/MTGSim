use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::ObjRef;
use mtg_ir::trigger::{Condition, EventPattern, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn trigger() -> TriggeredAbility {
    TriggeredAbility {
        intervening_if: Some(Condition::WasCastFor(KeywordId::Evoke)),
        ..super::event_trigger(
            EventPattern::ZoneChange {
                filter: Filter::SelfRef,
                from: None,
                to: Some(ZoneKind::Battlefield),
            },
            vec![Effect::Sacrifice {
                target: Affected::Ref(ObjRef::Source),
                by_its_controller: false,
            }],
        )
    }
}
