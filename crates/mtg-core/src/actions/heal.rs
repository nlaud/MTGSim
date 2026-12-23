use crate::game::Game;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_heal_damage(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::HealDamage { target } = eff else {
            return;
        };
        let affected = self.get_affected_groups(target, controller, context);
        for (gid, qty, _) in affected {
            self.modify_battlefield_state(gid, &qty, |state| {
                state.marked_damage = 0;
                state.deathtouch_damage = false;
            });
        }
    }
}
