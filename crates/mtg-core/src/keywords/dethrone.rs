use crate::combat::AttackTarget;
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{CounterKind, ObjRef, Value};
use mtg_ir::trigger::{AttackTargetFilter, EventPattern, TriggeredAbility};

pub(super) fn trigger() -> TriggeredAbility {
    super::event_trigger(
        EventPattern::AttacksTarget {
            attacker: Filter::SelfRef,
            target: AttackTargetFilter::PlayerWithMostLife,
        },
        vec![Effect::PutCounters {
            target: Affected::Ref(ObjRef::Source),
            counter: CounterKind::P1P1,
            count: Value::Fixed(Qty::ONE),
        }],
    )
}

impl Game {
    pub(crate) fn attacks_player_with_most_life(&self, attacker: GroupId) -> bool {
        let attacked = self
            .attacks
            .iter()
            .find(|attack| attack.attacker_group == attacker)
            .map(|attack| attack.target);
        let Some(AttackTarget::Player(seat)) = attacked else {
            return false;
        };
        self.players
            .iter()
            .filter(|player| !player.lost)
            .all(|player| player.life <= self.players[seat].life)
    }
}
