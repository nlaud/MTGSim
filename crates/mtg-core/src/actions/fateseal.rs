use crate::decision::LibraryArrangeKind;
use crate::game::Game;
use crate::library_actions::PendingArrange;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_fateseal(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Fateseal { count, player } = eff else {
            return;
        };
        let total = &self.eval_context_value(count, context) * &context.batch_qty;
        let n = total.to_usize().unwrap_or(0);
        if n == 0 {
            return;
        }
        let target_owner = self
            .eval_context_player(player, controller, context)
            .into_iter()
            .find(|&s| s != controller && !self.players[s].lost)
            .or_else(|| {
                (0..self.players.len()).find(|&s| s != controller && !self.players[s].lost)
            });
        let Some(owner) = target_owner else {
            return;
        };
        let cards = self.split_top_library_cards(owner, n);
        if cards.is_empty() {
            return;
        }
        self.start_arrange_batch(
            vec![PendingArrange {
                seat: controller,
                library_owner: owner,
                kind: LibraryArrangeKind::Fateseal,
                cards,
                answer: None,
            }],
            context,
        );
    }
}
