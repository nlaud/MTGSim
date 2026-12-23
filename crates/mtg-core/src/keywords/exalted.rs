use mtg_ir::card_type::CardType;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::obj_ref::{ObjRef, Value};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};

pub(super) fn trigger() -> TriggeredAbility {
    let one = Value::Fixed(crate::qty::Qty::ONE);
    super::event_trigger(
        EventPattern::Attacks {
            filter: Filter::And(vec![
                Filter::HasType(CardType::Creature),
                Filter::Controller(TargetController::You),
            ]),
            alone: true,
        },
        vec![Effect::PumpByValue {
            affected: Affected::Ref(ObjRef::Triggering),
            power: one.clone(),
            toughness: one,
        }],
    )
}
