use crate::game::Game;
use crate::object::GroupId;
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
        self.stamping_held = true;
        for (gid, _qty, _state) in affected {
            if self.transformed_since_put_on_stack(gid, context) {
                continue;
            }
            let _ = crate::multiface::transform_permanent(self, gid);
        }
        self.stamping_held = false;
        self.bump_characteristics_generation();
    }

    fn transformed_since_put_on_stack(&self, gid: GroupId, context: &ResolutionContext) -> bool {
        let Some(snapshot) = context.source_snapshot.as_ref() else {
            return false;
        };
        snapshot.old_group_id == gid
            && self
                .battlefield
                .find(gid)
                .is_some_and(|g| g.state.current_face != snapshot.state.current_face)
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
