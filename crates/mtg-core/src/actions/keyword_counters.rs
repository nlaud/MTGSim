use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{CounterKind, Value};

impl Game {
    pub(crate) fn put_keyword_counters(
        &mut self,
        keyword: KeywordId,
        count: &Value,
        controller: usize,
        context: &ResolutionContext,
    ) {
        let object = context.source_permanent();
        let renowns = keyword == KeywordId::Renown;
        let Some(group) = self.battlefield.find(object) else {
            return;
        };
        if renowns && group.state.renowned {
            return;
        }
        let holder = self.effective_controller(group);
        if renowns {
            self.modify_battlefield_state(object, &Qty::ONE, |state| state.renowned = true);
            self.bump_characteristics_generation();
        }
        let amount = &self.eval_context_value(count, context)
            * &Qty::from(self.counters_put_factor(controller, CounterKind::P1P1));
        let events_before = self.game_events.len();
        if amount > Qty::ZERO {
            self.apply_and_execute_event(PendingEvent::PutCounters {
                object,
                controller: holder,
                counter: CounterKind::P1P1,
                count: amount,
                qty: Qty::ONE,
            });
        }
        let got_counters = self.game_events[events_before..]
            .iter()
            .any(|event| matches!(event.kind, GameEventKind::Counters { .. }));
        if renowns || got_counters {
            self.game_events.push(GameEvent {
                kind: GameEventKind::KeywordDone {
                    keyword,
                    object,
                    other: None,
                },
                qty: Qty::ONE,
            });
        }
    }
}
