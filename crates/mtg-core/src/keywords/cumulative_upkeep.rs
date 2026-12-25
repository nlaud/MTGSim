use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use mtg_ir::cost::Cost;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::{CounterKind, ObjRef, Value};
use mtg_ir::trigger::TriggeredAbility;

pub(super) fn trigger(cost: &[Cost]) -> TriggeredAbility {
    super::at_your_upkeep(
        vec![
            Effect::PutCounters {
                target: Affected::Ref(ObjRef::Source),
                counter: CounterKind::Age,
                count: Value::Fixed(Qty::ONE),
            },
            Effect::UnlessPays {
                cost: cost
                    .iter()
                    .map(|cost| Cost::PerCounter {
                        counter: CounterKind::Age,
                        cost: Box::new(cost.clone()),
                    })
                    .collect(),
                effects: vec![Effect::Sacrifice {
                    target: Affected::Ref(ObjRef::Source),
                    by_its_controller: false,
                }],
                if_paid: false,
                otherwise: Vec::new(),
            },
        ],
        None,
    )
}

pub(crate) fn payable_in_the_upkeep(cost: &Cost) -> bool {
    matches!(
        cost,
        Cost::Mana(_) | Cost::PayLife(_) | Cost::DiscardCard(_) | Cost::Sacrifice { .. }
    )
}

fn value_times(value: &Value, times: u32) -> Value {
    match value {
        Value::Fixed(amount) => Value::Fixed(amount * &Qty::from(i64::from(times))),
        other => Value::Product(
            Box::new(Value::Fixed(Qty::from(i64::from(times)))),
            Box::new(other.clone()),
        ),
    }
}

pub(crate) fn cost_times(costs: Vec<Cost>, times: u32) -> Cost {
    match costs.into_iter().next() {
        Some(Cost::Mana(mana)) => Cost::Mana(mana.times(times)),
        Some(Cost::PayLife(amount)) => Cost::PayLife(value_times(&amount, times)),
        Some(Cost::DiscardCard(count)) => Cost::DiscardCard(value_times(&count, times)),
        Some(Cost::Sacrifice { filter, count }) => Cost::Sacrifice {
            filter,
            count: value_times(&count, times),
        },
        Some(Cost::Mill(count)) => Cost::Mill(count.saturating_mul(times)),
        Some(other) => other,
        None => Cost::Mana(mtg_ir::mana::ManaCost::default()),
    }
}

impl Game {
    pub(crate) fn source_counters(&self, source: GroupId, counter: CounterKind) -> Qty {
        self.battlefield
            .find(source)
            .map(|g| &g.state)
            .or_else(|| self.lki.get(source).map(|s| &s.state))
            .and_then(|state| state.counters.get(&counter).cloned())
            .unwrap_or(Qty::ZERO)
    }
}
