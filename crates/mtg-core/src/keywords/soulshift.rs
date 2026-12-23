use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{Cmp, ObjProperty, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::TriggeredAbility;
use mtg_ir::zone::ZoneKind;

pub(super) fn trigger(most: Value) -> TriggeredAbility {
    let spirit = Filter::And(vec![
        Filter::HasSubtype("Spirit".to_string()),
        Filter::PropertyCompare {
            prop: ObjProperty::ManaValue,
            cmp: Cmp::LessOrEqual,
            value: Box::new(most),
        },
    ]);
    TriggeredAbility {
        optional: true,
        ..super::dies(vec![Effect::ReturnCard {
            target: TargetSpec::single(TargetFilter::CardInYourGraveyard(spirit)),
            to: ZoneKind::Hand,
            transformed: false,
        }])
    }
}
