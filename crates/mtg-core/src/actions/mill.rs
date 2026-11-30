//! Mill (rule 701.17).

use crate::game::Game;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_mill(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Mill { count, player } = eff else {
            return;
        };
        let total = &self.eval_context_value(count, context) * &context.batch_qty;
        let cards = total.to_usize().unwrap_or(usize::MAX);
        for p in self.eval_context_player(player, controller, context) {
            self.mill_cards(p, cards);
        }
    }
}
