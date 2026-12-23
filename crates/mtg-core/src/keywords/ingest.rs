use crate::qty::Qty;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::trigger::{DamageTargetFilter, EventPattern, PlayerFilter, TriggeredAbility};

pub(super) fn trigger() -> TriggeredAbility {
    super::event_trigger(
        EventPattern::DealsDamage {
            source: Filter::SelfRef,
            target: DamageTargetFilter::Player(PlayerFilter::Any),
            combat_only: true,
        },
        vec![Effect::ExileTopOfLibrary {
            count: Value::Fixed(Qty::ONE),
            player: PlayerRef::TriggeringPlayer,
            face_down: false,
            look: false,
        }],
    )
}
