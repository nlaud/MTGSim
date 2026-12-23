use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{CounterKind, PlayerRef, Value};
use mtg_ir::trigger::{DamageTargetFilter, EventPattern, PlayerFilter, TriggeredAbility};

pub(super) fn trigger(count: Value) -> TriggeredAbility {
    super::event_trigger(
        EventPattern::DealsDamage {
            source: Filter::SelfRef,
            target: DamageTargetFilter::Player(PlayerFilter::Any),
            combat_only: true,
        },
        vec![Effect::GivePlayerCounters {
            player: PlayerRef::TriggeringPlayer,
            counter: CounterKind::Poison,
            count,
        }],
    )
}
