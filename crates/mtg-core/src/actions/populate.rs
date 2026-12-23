use crate::decision::{DecisionRequest, PermanentPickPurpose};
use crate::game::Game;
use crate::object::{GroupId, ObjectKind};
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_populate(
        &mut self,
        _eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let options: Vec<GroupId> = self
            .battlefield
            .groups
            .iter()
            .filter(|g| {
                self.effective_controller(g) == controller
                    && matches!(g.state.kind, ObjectKind::Token(_))
                    && self.with_characteristics(g, |c| c.card_types.contains(&CardType::Creature))
            })
            .map(|g| g.id)
            .collect();
        match options.as_slice() {
            [] => {}
            [only] => {
                self.create_token_copy_of(controller, *only, context, step_res);
            }
            _ => {
                let asker = self.stack_group_asker(context.source);
                context.pending = Some(PendingResolutionChoice::Populate { controller });
                self.pending_request = Some(DecisionRequest::ChoosePermanent {
                    seat: controller,
                    purpose: PermanentPickPurpose::Populate,
                    options,
                    cancellable: false,
                    source_name: asker.source_name,
                    text: asker.text,
                });
            }
        }
    }
}
