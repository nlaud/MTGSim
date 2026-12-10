//! Class levels (rule 717): a designation that any permanent can have.

use crate::Group;
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use mtg_ir::effect::Effect;

impl Game {
    /// "This Class's level becomes N" (rule 717.2a). The level stays with the permanent even
    /// if it stops being a Class, and it is not a copiable value (rule 717.2b).
    pub(crate) fn action_set_class_level(&mut self, eff: &Effect, context: &mut ResolutionContext) {
        let Effect::SetClassLevel { level } = eff else {
            return;
        };
        let class = context.source_permanent();
        if self.battlefield.find(class).is_none() {
            return;
        }
        let level = *level;
        let gid = self
            .modify_battlefield_state(class, &Qty::ONE, |s| s.class_level = level)
            .unwrap_or(class);
        self.bump_characteristics_generation();
        self.game_events.push(GameEvent {
            kind: GameEventKind::ClassLevelUp { object: gid, level },
            qty: Qty::ONE,
        });
    }

    /// Shuffles a player's library (rule 701.24) and tells the triggers about it.
    pub(crate) fn shuffle_library(&mut self, seat: usize) {
        let runs = std::mem::take(&mut self.players[seat].library.runs);
        let counted: Vec<(crate::object::ObjectState, Qty)> =
            runs.into_iter().map(|g| (g.state, g.qty)).collect();
        for (state, qty) in self.rng.shuffle_multiset(counted) {
            let gid = self.gen_group_id();
            self.players[seat]
                .library
                .push_bottom(Group::new(gid, qty, state));
        }
        self.game_events.push(crate::events::GameEvent {
            kind: crate::events::GameEventKind::Shuffles { player: seat },
            qty: Qty::ONE,
        });
    }

    /// Station: charge counters equal to the power of the creature that was tapped (rule
    /// 702.184a). The power was fixed when the cost was paid and rides along as the ability's X.
    pub(crate) fn action_station_counters(
        &mut self,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let count = context.x_value.clone().unwrap_or(Qty::ZERO);
        let put = Effect::PutCounters {
            target: mtg_ir::effect::Affected::Ref(mtg_ir::obj_ref::ObjRef::Source),
            counter: mtg_ir::obj_ref::CounterKind::Charge,
            count: mtg_ir::Value::Fixed(count),
        };
        self.execute_effect(&put, controller, context);
    }

    /// This permanent becomes solved: a designation that stays until it leaves the battlefield
    /// (rules 720.3a and 720.3b).
    pub(crate) fn action_become_solved(&mut self, context: &mut ResolutionContext) {
        let case = context.source_permanent();
        if self.battlefield.find(case).is_none() {
            return;
        }
        self.modify_battlefield_state(case, &Qty::ONE, |s| s.solved = true);
        self.bump_characteristics_generation();
    }
}
