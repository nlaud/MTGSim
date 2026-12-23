use crate::game::Game;
use crate::qty::Qty;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{ObjRef, Value};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};

pub(super) fn trigger() -> TriggeredAbility {
    super::event_trigger(
        EventPattern::Attacks {
            filter: Filter::SelfRef,
            alone: false,
        },
        vec![Effect::PumpByValue {
            affected: Affected::Ref(ObjRef::Source),
            power: Value::OpponentsAttackedThisCombat,
            toughness: Value::OpponentsAttackedThisCombat,
        }],
    )
}

impl Game {
    pub(crate) fn opponents_attacked_this_combat(&self, seat: usize) -> Qty {
        if seat == self.active_player {
            Qty::from(self.players_attacked_this_combat.len())
        } else {
            Qty::ZERO
        }
    }
}
