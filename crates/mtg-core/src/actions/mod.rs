//! Keyword actions (rule 701), one file per action.
//!
//! Adding an action adds one file here, one `mod` line and one line to the table in
//! `execute_action`.
//! `execute_action` returns false for an effect that is not a keyword action, and
//! `Game::execute_effect` resolves that effect itself.

mod attach;
mod counter;
mod create;
mod destroy;
mod discard;
mod exile;
mod exile_linked;
mod mill;
mod sacrifice;
mod tap;
mod transform;

use crate::game::Game;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    /// The table of keyword actions: the effect variant, and the function that carries it out.
    pub(crate) fn execute_action(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) -> bool {
        match eff {
            Effect::Destroy { .. } => self.action_destroy(eff, controller, context, step_res),
            Effect::MayCastExiled { .. } => {
                self.action_may_cast_exiled(eff, controller, context, step_res)
            }
            Effect::ReturnExiledWith { .. } => {
                self.action_return_exiled_with(eff, controller, context, step_res)
            }
            Effect::Exile { .. } | Effect::ExileFaceDown { .. } => {
                self.action_exile(eff, controller, context, step_res)
            }
            Effect::Tap { .. } | Effect::Untap { .. } => {
                self.action_tap_or_untap(eff, controller, context, step_res)
            }
            Effect::CreateToken { .. } => {
                self.action_create_token(eff, controller, context, step_res)
            }
            Effect::CreateTokenCopy { .. } => {
                self.action_create_token_copy(eff, controller, context, step_res)
            }
            Effect::Sacrifice { .. } => self.action_sacrifice(eff, controller, context, step_res),
            Effect::Discard { .. } => self.action_discard(eff, controller, context, step_res),
            Effect::Mill { .. } => self.action_mill(eff, controller, context, step_res),
            Effect::CounterUnlessPays { .. } => {
                self.action_counter_unless_pays(eff, controller, context, step_res)
            }
            Effect::CounterAllSpells { .. } => {
                self.action_counter_all_spells(eff, controller, context, step_res)
            }
            Effect::CounterSpell { .. } => {
                self.action_counter_spell(eff, controller, context, step_res)
            }
            Effect::Attach { .. } => self.action_attach(eff, controller, context, step_res),
            Effect::Unattach => self.action_unattach(eff, controller, context, step_res),
            Effect::Transform { .. } => self.action_transform(eff, controller, context, step_res),
            Effect::Flip { .. } => self.action_flip(eff, controller, context, step_res),
            _ => return false,
        }
        true
    }
}
