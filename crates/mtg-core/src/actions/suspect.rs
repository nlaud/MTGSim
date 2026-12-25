use crate::game::Game;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_suspect(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Suspect { target } = eff else {
            return;
        };
        let affected = self.get_affected_groups(target, controller, context);
        for (gid, qty, state) in affected {
            if !state.suspected {
                self.modify_battlefield_state(gid, &qty, |s| s.suspected = true);
            }
        }
    }

    pub(crate) fn action_end_suspected(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let Effect::EndSuspected { target } = eff else {
            return;
        };
        for (gid, qty, state) in self.get_affected_groups(target, controller, context) {
            if state.suspected {
                self.modify_battlefield_state(gid, &qty, |s| s.suspected = false);
            }
        }
    }
}
