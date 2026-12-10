//! Counters on players: poison, energy and experience (rule 122.1).

use crate::game::*;
use crate::qty::Qty;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    /// The player gets counters of one kind.
    pub(crate) fn give_player_counters(&mut self, seat: usize, counter: CounterKind, count: &Qty) {
        if !count.is_positive() {
            return;
        }
        let entry = self.players[seat]
            .counters
            .entry(counter)
            .or_insert(Qty::ZERO);
        *entry += count;
    }

    /// How many counters of a kind a player has.
    pub fn player_counter_count(&self, seat: usize, counter: CounterKind) -> Qty {
        self.players[seat]
            .counters
            .get(&counter)
            .cloned()
            .unwrap_or(Qty::ZERO)
    }
}

impl Game {
    /// Whether the player has the counters that a counter cost asks for (rules 107.14 and 107.17a).
    pub(crate) fn can_pay_player_counters_cost(
        &self,
        seat: usize,
        kind: CounterKind,
        count: &mtg_ir::obj_ref::Value,
    ) -> bool {
        match count {
            mtg_ir::obj_ref::Value::Fixed(q) => self.player_counter_count(seat, kind) >= *q,
            _ => false,
        }
    }

    /// Removes the counters that a counter cost asks for (rules 107.14 and 107.17a).
    pub(crate) fn pay_player_counters_cost(
        &mut self,
        seat: usize,
        kind: CounterKind,
        count: &mtg_ir::obj_ref::Value,
    ) -> Result<(), crate::decision::DecisionError> {
        if !self.can_pay_player_counters_cost(seat, kind, count) {
            return Err(crate::decision::DecisionError::InvalidDecision(
                "Not enough counters".to_string(),
            ));
        }
        if let mtg_ir::obj_ref::Value::Fixed(q) = count {
            let entry = self.players[seat].counters.entry(kind).or_insert(Qty::ZERO);
            *entry -= q;
        }
        Ok(())
    }
}
