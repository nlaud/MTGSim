//! Moving cards from the library to the hand without drawing them (rule 121.5).

use crate::game::Game;
use crate::object::GroupId;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_put_top_into_hand(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::PutTopIntoHand { count, player } = eff else {
            return;
        };
        let total = &self.eval_context_value(count, context) * &context.batch_qty;
        let cards = total.to_usize().unwrap_or(usize::MAX);
        for p in self.eval_context_player(player, controller, context) {
            let mut next_gid = self.next_group_id;
            let taken = self.players[p].library.pop_top(cards, || {
                let id = GroupId(next_gid);
                next_gid += 1;
                id
            });
            self.next_group_id = next_gid;
            for group in taken {
                let gid = self.gen_group_id();
                self.players[p]
                    .hand
                    .insert(group.state, group.qty, false, gid);
            }
        }
    }
}
