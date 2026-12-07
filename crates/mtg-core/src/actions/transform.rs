//! Transform (rule 701.28) and flip.

use crate::game::Game;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_transform(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Transform { target } = eff else {
            return;
        };
        let affected = self.get_affected_groups(target, controller, context);
        // The permanents that transform together get their new timestamps together (rule 613.7m).
        self.stamping_held = true;
        for (gid, _qty, _state) in affected {
            let _ = crate::multiface::transform_permanent(self, gid);
        }
        self.stamping_held = false;
        self.bump_characteristics_generation();
    }

    pub(crate) fn action_flip(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Flip { target } = eff else {
            return;
        };
        let affected = self.get_affected_groups(target, controller, context);
        for (gid, _qty, _state) in affected {
            let _ = crate::multiface::flip_permanent(self, gid);
        }
    }
}
