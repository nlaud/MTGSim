use crate::decision::LibraryArrangeKind;
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::library_actions::PendingArrange;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::Effect;

impl Game {
    fn surveil_bonus(&self, seat: usize) -> usize {
        self.static_modifications_of(seat)
            .into_iter()
            .fold(0, |bonus, (modification, copies)| match modification {
                ContinuousModification::SurveilBonus(extra) => {
                    bonus.saturating_add((extra as usize).saturating_mul(copies))
                }
                _ => bonus,
            })
    }

    pub(crate) fn action_surveil(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Surveil { count, player } = eff else {
            return;
        };
        let total = &self.eval_context_value(count, context) * &context.batch_qty;
        let base_n = total.to_usize().unwrap_or(0);
        if base_n == 0 {
            return;
        }
        let seats = self.apnap_order(self.eval_context_player(player, controller, context));
        let mut arranges = Vec::new();
        for seat in seats {
            let n = base_n.saturating_add(self.surveil_bonus(seat));
            let cards = self.split_top_library_cards(seat, n);
            if cards.is_empty() {
                self.game_events.push(GameEvent {
                    kind: GameEventKind::Surveil { player: seat },
                    qty: Qty::ONE,
                });
            } else {
                arranges.push(PendingArrange {
                    seat,
                    library_owner: seat,
                    kind: LibraryArrangeKind::Surveil,
                    cards,
                    answer: None,
                });
            }
        }
        self.start_arrange_batch(arranges, context);
    }
}
