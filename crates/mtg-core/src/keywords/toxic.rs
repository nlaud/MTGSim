use crate::continuous::ComputedAbility;
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use mtg_ir::Ability;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{CounterKind, Value};

fn total_toxic(abilities: &[ComputedAbility]) -> Qty {
    let mut total = Qty::ZERO;
    for entry in abilities {
        if let Ability::KeywordWith(keyword) = &entry.ability
            && keyword.kind == KeywordId::Toxic
            && let Some(Value::Fixed(amount)) = &keyword.value
        {
            total += &(amount * &Qty::from(i64::from(entry.copies)));
        }
    }
    total
}

impl Game {
    fn toxic_value_of(&self, source: GroupId) -> Qty {
        self.battlefield.find(source).map_or(Qty::ZERO, |group| {
            self.with_characteristics(group, |c| total_toxic(&c.abilities))
        })
    }

    pub(crate) fn give_toxic_poison(&mut self, source: GroupId, player: usize, hits: &Qty) {
        let each = self.toxic_value_of(source);
        if each.is_positive() {
            self.give_player_counters(player, CounterKind::Poison, &(&each * hits));
        }
    }
}
