use crate::qty::Qty;
use mtg_ir::PlayerStat;
use mtg_ir::ability::StaticAbility;
use mtg_ir::obj_ref::{Cmp, CounterKind, PlayerRef, Value};
use mtg_ir::replacement::ReplacementKind;
use mtg_ir::trigger::Condition;

pub(super) fn enters_with(count: Value) -> StaticAbility {
    super::as_enters(
        ReplacementKind::EntersWithCounters {
            filter: None,
            counter: CounterKind::P1P1,
            count,
        },
        Some(Condition::Compare {
            lhs: Value::PlayerStat {
                stat: PlayerStat::DamageToOpponentsThisTurn,
                player: PlayerRef::You,
            },
            cmp: Cmp::Greater,
            rhs: Value::Fixed(Qty::ZERO),
        }),
    )
}
