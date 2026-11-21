//! Rules for Auras, Equipment, Fortifications, Sagas and Battles (Rules 301, 303, 310, 714).

use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::PlayerId;
use crate::qty::Qty;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    /// Rule 714.3b: As a player's precombat main phase begins, that player puts a lore counter
    /// on each Saga they control.
    pub fn advance_sagas(&mut self) {
        let active = PlayerId(self.active_player);
        let mut updates = Vec::new();
        for g in &self.battlefield.groups {
            if g.state.controller == active {
                if let Some(def) = self.get_card_def(&g.state.kind) {
                    if def
                        .face
                        .subtypes
                        .iter()
                        .any(|s| s.eq_ignore_ascii_case("Saga"))
                    {
                        let current = g
                            .state
                            .counters
                            .get(&CounterKind::Lore)
                            .cloned()
                            .unwrap_or(Qty::ZERO);
                        let next = &current + &Qty::ONE;
                        updates.push((g.id, next.to_i64().unwrap_or(1) as u32));
                    }
                }
            }
        }
        for (gid, new_lore) in updates {
            self.modify_battlefield_state(gid, &Qty::ONE, |state| {
                state
                    .counters
                    .insert(CounterKind::Lore, Qty::Small(new_lore as i64));
            });
            self.bump_characteristics_generation();
            self.game_events.push(GameEvent {
                kind: GameEventKind::SagaChapter {
                    saga: gid,
                    chapter: Some(new_lore),
                },
                qty: Qty::ONE,
            });
        }
    }
}
