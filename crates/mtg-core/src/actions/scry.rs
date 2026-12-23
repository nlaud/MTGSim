use crate::decision::LibraryArrangeKind;
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::library_actions::PendingArrange;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_scry(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Scry { count, player } = eff else {
            return;
        };
        let total = &self.eval_context_value(count, context) * &context.batch_qty;
        let n = total.to_usize().unwrap_or(0);
        if n == 0 {
            return;
        }
        let seats = self.apnap_order(self.eval_context_player(player, controller, context));
        let mut arranges = Vec::new();
        for seat in seats {
            let cards = self.split_top_library_cards(seat, n);
            if cards.is_empty() {
                self.game_events.push(GameEvent {
                    kind: GameEventKind::Scry { player: seat },
                    qty: Qty::ONE,
                });
            } else {
                arranges.push(PendingArrange {
                    seat,
                    library_owner: seat,
                    kind: LibraryArrangeKind::Scry,
                    cards,
                    answer: None,
                });
            }
        }
        self.start_arrange_batch(arranges, context);
    }
}
