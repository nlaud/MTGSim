use crate::game::Game;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_goad(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Goad { target } = eff else {
            return;
        };
        let objects: Vec<_> = self
            .get_affected_groups(target, controller, context)
            .into_iter()
            .map(|(gid, _, _)| gid)
            .collect();
        self.apply_effect_to_objects(
            &objects,
            ContinuousModification::GoadedBy(controller),
            EffectDuration::UntilYourNextTurn,
            context.source_permanent(),
            controller,
        );
    }
}
