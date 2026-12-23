use crate::catalog::TokenDef;
use crate::game::Game;
use crate::qty::Qty;
use crate::queued_choices::QueuedChoice;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;
use mtg_ir::mana::Color;

impl Game {
    pub(crate) fn action_recruit(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Recruit { player } = eff else {
            return;
        };
        let seats = self.eval_context_player(player, controller, context);
        for seat in self.apnap_order(seats) {
            context.queued_choices.push(QueuedChoice::Recruit { seat });
        }
        self.run_queued_choices(context);
    }

    pub(crate) fn begin_recruit(&mut self, seat: usize, context: &mut ResolutionContext) {
        context.last_nonland_discarded = 0;
        self.draw_cards(seat, 1);
        context
            .queued_choices
            .insert(0, QueuedChoice::RecruitAfterDiscard { seat });
        context
            .queued_choices
            .insert(0, QueuedChoice::Discard { seat, count: 1 });
    }

    pub(crate) fn finish_recruit(&mut self, seat: usize, context: &mut ResolutionContext) {
        let nonlands = context.last_nonland_discarded;
        context.last_nonland_discarded = 0;
        if nonlands == 0 {
            return;
        }
        let soldier = TokenDef::creature(&["Human", "Soldier"], Color::White, 1, 1);
        self.create_tokens_for(seat, soldier, Qty::ONE);
    }
}
