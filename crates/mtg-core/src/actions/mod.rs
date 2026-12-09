//! Keyword actions (rule 701), one file per action.
//!
//! Adding an action adds one file here, one `mod` line and one line to the table in
//! `execute_action`.
//! `execute_action` returns false for an effect that is not a keyword action, and
//! `Game::execute_effect` resolves that effect itself.

mod attach;
mod become_copy;
mod copy_effects;
mod counter;
mod create;
mod destroy;
mod discard;
mod exile;
mod exile_linked;
mod flicker;
mod mill;
mod put_top;
mod return_to_owner;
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
            Effect::CreateNamedToken { .. } => {
                self.action_create_named_token(eff, controller, context, step_res)
            }
            Effect::CreateTokenCopy { .. } | Effect::CreateTokenCopyOfLastTarget { .. } => {
                self.action_create_token_copy(eff, controller, context, step_res)
            }
            Effect::Sacrifice { .. } => self.action_sacrifice(eff, controller, context, step_res),
            Effect::Discard { .. } => self.action_discard(eff, controller, context, step_res),
            Effect::SacrificeChoice { .. } => {
                self.action_sacrifice_choice(eff, controller, context)
            }
            Effect::Mill { .. } => self.action_mill(eff, controller, context, step_res),
            Effect::PutTopIntoHand { .. } => {
                self.action_put_top_into_hand(eff, controller, context, step_res)
            }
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
            Effect::AttachCreatedToken { .. } => {
                self.action_attach_created_token(eff, controller, context, step_res)
            }
            Effect::TakeFromOutsideGame { .. } => {
                self.action_take_from_outside_game(eff, controller, context, step_res)
            }
            Effect::PutSticker { .. } => {
                self.action_put_sticker(eff, controller, context, step_res)
            }
            Effect::CreateEmblem { .. } => {
                self.action_create_emblem(eff, controller, context, step_res)
            }
            Effect::Transform { .. } => self.action_transform(eff, controller, context, step_res),
            Effect::BecomeCopy { .. } => {
                self.action_become_copy(eff, controller, context, step_res)
            }
            Effect::Flip { .. } => self.action_flip(eff, controller, context, step_res),
            Effect::SetClassLevel { .. } => self.action_set_class_level(eff, context),
            Effect::BecomeSolved => self.action_become_solved(context),
            Effect::SetPrepared { prepared, .. } => {
                self.action_set_prepared(eff, controller, context, *prepared)
            }
            Effect::RestartGame { .. } => self.action_restart_game(eff, controller, context),
            Effect::BecomeDayNight { .. } => self.action_become_day_night(eff),
            Effect::BecomeMonarch { .. } => self.action_become_monarch(eff, controller, context),
            Effect::TakeInitiative { .. } => self.action_take_initiative(eff, controller, context),
            Effect::RadiationCheck { .. } => self.action_radiation_check(eff, controller, context),
            Effect::IncreaseSpeed { .. } => self.action_increase_speed(eff, controller, context),
            Effect::ControlPlayer { .. } => self.action_control_player(eff, controller, context),
            Effect::EndTurnOrPhase { combat_only } => self.action_end_turn_or_phase(*combat_only),
            Effect::StationCounters => self.action_station_counters(controller, context),
            Effect::Flicker { .. } => self.action_flicker(eff, controller, context),
            Effect::ReturnToHand { .. } | Effect::PutOnTopOfLibrary { .. } => {
                self.action_return_to_owner(eff, controller, context, step_res)
            }
            Effect::OpenAttraction => self.open_attraction(controller),
            Effect::Meld { .. } => self.action_meld(eff, controller, context),
            Effect::UnlockDoor { .. } | Effect::LockDoor { .. } => {
                self.action_room_door(eff, controller, context, step_res)
            }
            Effect::TurnFaceDown { .. }
            | Effect::TurnFaceUp { .. }
            | Effect::RevealFaceDown { .. }
            | Effect::Manifest { .. } => self.action_face_down(eff, controller, context, step_res),
            Effect::PutExiledToGraveyard { owner } => {
                self.action_put_exiled_to_graveyard(owner, controller, context);
            }
            Effect::CopyForEachCouldTarget { .. } => {
                self.action_copy_for_each_could_target(eff, controller, context, step_res)
            }
            Effect::CopyWithTarget { .. } => {
                self.action_copy_with_target(eff, controller, context, step_res)
            }
            Effect::NoteCardName { .. } => self.action_note_card_name(context),
            Effect::CastCopy { .. }
            | Effect::CastCopyByName { .. }
            | Effect::CastNotedCopy { .. }
            | Effect::CastExiled { .. } => {
                self.action_cast_copy(eff, controller, context, step_res)
            }
            _ => return false,
        }
        true
    }
}
