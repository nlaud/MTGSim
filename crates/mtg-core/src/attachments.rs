use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    pub fn advance_sagas(&mut self) {
        let sagas: Vec<(GroupId, Qty)> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| {
                self.with_characteristics(g, |chars| {
                    chars.controller == self.active_player
                        && chars.subtypes.iter().any(|s| s == "Saga")
                        && crate::read_ahead::final_chapter_of(chars) > 0
                })
            })
            .map(|g| (g.id, g.qty.clone()))
            .collect();
        for (saga, qty) in sagas {
            self.apply_and_execute_event(PendingEvent::PutCounters {
                object: saga,
                controller: self.active_player,
                counter: CounterKind::Lore,
                count: Qty::from(self.counters_put_factor(self.active_player, CounterKind::Lore)),
                qty,
            });
        }
        self.roll_to_visit_attractions();
    }
}
