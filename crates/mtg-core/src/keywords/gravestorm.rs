use crate::events::GameEventKind;
use crate::game::Game;
use crate::qty::Qty;
use crate::zone::ZoneId;
use mtg_ir::obj_ref::Value;
use mtg_ir::trigger::TriggeredAbility;

pub(super) fn trigger() -> TriggeredAbility {
    super::storm::copy_for_each(Value::PermanentsBuriedThisTurn)
}

impl Game {
    pub(crate) fn permanents_buried_this_turn(&self) -> Qty {
        self.events_this_turn()
            .filter(|event| {
                matches!(
                    event.kind,
                    GameEventKind::ZoneChange {
                        from: ZoneId::Battlefield,
                        to: ZoneId::Graveyard(_),
                        ..
                    }
                )
            })
            .fold(Qty::ZERO, |sum, event| &sum + &event.qty)
    }
}
