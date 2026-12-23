use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{ObjRef, PlayerRef, Value};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};

pub(super) fn trigger(count: Value) -> TriggeredAbility {
    super::event_trigger(
        EventPattern::Attacks {
            filter: Filter::SelfRef,
            alone: false,
        },
        vec![Effect::SacrificeChoice {
            player: PlayerRef::DefendingPlayer(ObjRef::Source),
            filter: Filter::And(Vec::new()),
            count,
        }],
    )
}
