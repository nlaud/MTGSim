mod adapt;
mod airbend;
mod amass;
mod applied_effect;
mod assimilate;
mod attach;
mod become_copy;
mod behold;
mod blight;
mod bolster;
mod cast_if_able;
mod chosen_permanent;
mod clash;
pub(crate) mod connive;
mod copy_effects;
mod counter;
mod create;
mod destroy;
mod detain;
mod discard;
pub(crate) mod discover;
mod dungeon_rooms;
pub(crate) mod earthbend;
mod empower_jace;
mod endure;
mod exchange;
mod exert;
mod exile;
mod exile_linked;
pub(crate) mod explore;
mod fateseal;
mod fight;
mod flicker;
mod goad;
mod harness;
mod heal;
mod incubate;
mod keyword_counters;
mod learn;
mod look_top;
mod mill;
mod monstrosity;
mod populate;
mod proliferate;
mod put_top;
mod recruit;
mod regenerate;
mod return_to_owner;
mod reveal;
mod ring;
mod sacrifice;
mod scale;
mod scry;
mod search;
mod shuffle;
mod support;
mod surveil;
mod suspect;
mod tap;
mod time_travel;
mod transform;
pub(crate) mod villainous;
pub(crate) mod vote;
mod waterbend;

use crate::game::Game;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn execute_action(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) -> bool {
        match eff {
            Effect::Destroy { .. } => self.action_destroy(eff, controller, context, step_res),
            Effect::Regenerate { .. } => self.action_regenerate(eff, controller, context, step_res),
            Effect::ScalePt { .. } => self.action_scale_pt(eff, controller, context, step_res),
            Effect::DoubleLife { .. } => {
                self.action_double_life(eff, controller, context, step_res)
            }
            Effect::DoubleCounters { .. } => {
                self.action_double_counters(eff, controller, context, step_res)
            }
            Effect::DoubleMana { .. } => {
                self.action_double_mana(eff, controller, context, step_res)
            }
            Effect::Fight { .. } => self.action_fight(eff, controller, context, step_res),
            Effect::ExchangeControl { .. } => {
                self.action_exchange_control(eff, controller, context, step_res)
            }
            Effect::ExchangeLifeTotals { .. } => {
                self.action_exchange_life_totals(eff, controller, context, step_res)
            }
            Effect::ExchangeZones { .. } => {
                self.action_exchange_zones(eff, controller, context, step_res)
            }
            Effect::ExchangeLifeWithToughness { .. } => {
                self.action_exchange_life_with_toughness(eff, controller, context, step_res)
            }
            Effect::GrantToCards { cards, abilities } => {
                self.grant_to_cards(cards, abilities, controller, context);
            }
            Effect::CastForMadness { cost } => {
                self.offer_madness_cast(cost, controller, context);
            }
            Effect::CastForMiracle { cost } => {
                self.offer_miracle_cast(cost, controller, context);
            }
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
            Effect::CreateTokenCopy { .. }
            | Effect::CreateTokenCopyOfSource { .. }
            | Effect::CreateTokenCopyOf { .. } => {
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
            Effect::UnearthSource => self.unearth(controller, context),
            Effect::TokenOfSource(kind) => {
                self.token_of_source(*kind, controller, context, step_res)
            }
            Effect::SacrificeEncored(encored) => self.sacrifice_encored(*encored, controller),
            Effect::SacrificeAtTheEndStep { object } => {
                self.sacrifice_at_the_end_step(object, controller, context);
            }
            Effect::AttachToCreatedToken => self.attach_to_created_token(context),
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
            Effect::CopySpellTimes { .. } => {
                self.action_copy_spell_times(eff, controller, context, step_res)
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
            Effect::Scry { .. } => self.action_scry(eff, controller, context, step_res),
            Effect::Surveil { .. } => self.action_surveil(eff, controller, context, step_res),
            Effect::Fateseal { .. } => self.action_fateseal(eff, controller, context, step_res),
            Effect::Shuffle { .. } => self.action_shuffle(eff, controller, context, step_res),
            Effect::ShuffleIntoLibrary { .. } => {
                self.action_shuffle_into_library(eff, controller, context, step_res)
            }
            Effect::RevealCards { .. } => {
                self.action_reveal_cards(eff, controller, context, step_res)
            }
            Effect::RevealUntil { .. } => {
                self.action_reveal_until(eff, controller, context, step_res)
            }
            Effect::SearchLibrary { .. } => {
                self.action_search_library(eff, controller, context, step_res)
            }
            Effect::LookAtTop { .. } => self.action_look_at_top(eff, controller, context, step_res),
            Effect::DrawAndReveal { .. } => {
                self.action_draw_and_reveal(eff, controller, context, step_res)
            }
            Effect::Clash { .. } => self.action_clash(eff, controller, context, step_res),
            Effect::Vote { .. } => self.action_vote(eff, controller, context, step_res),
            Effect::Explore { .. } => self.action_explore(eff, controller, context, step_res),
            Effect::Learn => self.action_learn(eff, controller, context, step_res),
            Effect::Detain { .. } => self.action_detain(eff, controller, context, step_res),
            Effect::Monstrosity { .. } => {
                self.action_monstrosity(eff, controller, context, step_res)
            }
            Effect::Proliferate => self.action_proliferate(eff, controller, context, step_res),
            Effect::Populate => self.action_populate(eff, controller, context, step_res),
            Effect::KeywordCounters { keyword, count } => {
                self.put_keyword_counters(*keyword, count, controller, context)
            }
            Effect::Exploit => self.begin_exploit(controller, context),
            Effect::Encode => self.begin_encoding(controller, context),
            Effect::Myriad => self.begin_myriad(controller, context),
            Effect::GiveGift(gift) => self.give_gift(*gift, controller, context),
            Effect::Firebend { count } => self.firebend(count, controller, context),
            Effect::Bolster { .. } => self.action_bolster(eff, controller, context, step_res),
            Effect::Support { .. } => self.action_support(eff, controller, context, step_res),
            Effect::Adapt { .. } => self.action_adapt(eff, controller, context, step_res),
            Effect::Amass { .. } => self.action_amass(eff, controller, context, step_res),
            Effect::ExileHaunting { target } => self.exile_haunting(target, controller, context),
            Effect::Goad { .. } => self.action_goad(eff, controller, context, step_res),
            Effect::EachPlayerLosesLifeUnless { .. } => {
                self.action_each_player_loses_life_unless(eff, controller, context, step_res)
            }
            Effect::Connive { .. } => self.action_connive(eff, controller, context, step_res),
            Effect::Incubate { .. } => self.action_incubate(eff, controller, context, step_res),
            Effect::HealDamage { .. } => {
                self.action_heal_damage(eff, controller, context, step_res)
            }
            Effect::Recruit { .. } => self.action_recruit(eff, controller, context, step_res),
            Effect::RingTempts { .. } => {
                self.action_ring_tempts(eff, controller, context, step_res)
            }
            Effect::EndSuspected { .. } => self.action_end_suspected(eff, controller, context),
            Effect::BecomeBlocked { target } => {
                self.action_become_blocked(target, controller, context)
            }
            Effect::PhaseOut { .. } => self.action_phase_out(eff, controller, context, step_res),
            Effect::Suspect { .. } => self.action_suspect(eff, controller, context, step_res),
            Effect::BecomeSaddled { target } => self.become_saddled(target, controller, context),
            Effect::Harness { .. } => self.action_harness(eff, controller, context, step_res),
            Effect::VillainousChoice { .. } => {
                self.action_villainous_choice(eff, controller, context, step_res)
            }
            Effect::Endure { .. } => self.action_endure(eff, controller, context, step_res),
            Effect::GainSuspend { target } => self.gain_suspend(target, context),
            Effect::BecomePlotted { target } => self.become_plotted(target, context),
            Effect::MayPlay { target, window } => {
                self.give_play_permit(target, *window, controller, context);
            }
            Effect::ExileWarped { target } => self.exile_warped(target, controller, context),
            Effect::BecomeForetold { target, ability } => {
                self.become_foretold(target, ability.as_deref(), context);
            }
            Effect::PlayCardIfAble { player, from } => {
                self.play_card_if_able(player, *from, controller, context);
            }
            Effect::PlayExiled { suspended } => {
                self.offer_exiled_cards(*suspended, controller, context);
            }
            Effect::Cascade => self.cascade(controller, context),
            Effect::Demonstrate => self.demonstrate(controller, context),
            Effect::Fabricate { count } => self.fabricate(count, controller, context),
            Effect::Mentor { .. } => self.mentor(controller, context),
            Effect::Pair(partner) => self.pair_by_soulbond(*partner, controller, context),
            Effect::Ripple { count } => self.ripple(count, controller, context),
            Effect::SwapWithAuraInHand => self.ask_aura_swap(controller, context),
            Effect::TimeTravel { .. } => {
                self.action_time_travel(eff, controller, context, step_res)
            }
            Effect::Discover { .. } => self.action_discover(eff, controller, context, step_res),
            Effect::Blight { .. } => self.action_blight(eff, controller, context, step_res),
            Effect::Airbend { .. } => self.action_airbend(eff, controller, context, step_res),
            Effect::Earthbend { .. } => self.action_earthbend(eff, controller, context, step_res),
            Effect::ReturnCrafted => self.return_crafted(context),
            Effect::Awaken { count, .. } => self.awaken(count, controller, context),
            Effect::Backup {
                count, abilities, ..
            } => self.back_up(count, abilities, controller, context),
            Effect::EmpowerJace { .. } => {
                self.action_empower_jace(eff, controller, context, step_res)
            }
            Effect::Assimilate { .. } => self.action_assimilate(eff, controller, context, step_res),
            Effect::ReturnEarthbent => self.action_return_earthbent(controller, context),
            _ => return false,
        }
        true
    }
}
