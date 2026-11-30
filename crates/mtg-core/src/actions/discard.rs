//! Discard (rule 701.9).

use crate::game::Game;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_discard(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Discard { count, player } = eff else {
            return;
        };
        let total = &self.eval_context_value(count, context) * &context.batch_qty;
        let wanted = total.to_usize().unwrap_or(usize::MAX);
        // One player chooses at a time, and the spell waits for the answer.
        if let Some(p) = self
            .eval_context_player(player, controller, context)
            .into_iter()
            .next()
        {
            self.discard_from_hand(p, wanted);
        }
    }
}
