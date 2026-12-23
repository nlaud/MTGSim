use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{ObjRef, PlayerRef, Value};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};

pub(super) fn trigger(amount: Value) -> TriggeredAbility {
    super::event_trigger(
        EventPattern::BecomesBlocked {
            attacker: Filter::SelfRef,
            blocker: None,
            count: None,
        },
        vec![Effect::LoseLife {
            amount,
            player: PlayerRef::DefendingPlayer(ObjRef::Source),
        }],
    )
}
