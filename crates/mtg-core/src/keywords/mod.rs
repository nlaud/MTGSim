mod absorb;
mod affinity;
mod afflict;
mod afterlife;
mod among;
mod amplify;
mod annihilator;
mod as_though;
mod ascend;
mod aura_swap;
mod banding;
mod battle_cry;
mod bloodthirst;
mod bushido;
pub(crate) mod cascade;
mod champion;
mod changeling;
pub(crate) mod conspire;
mod convoke;
mod cumulative_upkeep;
mod deathtouch;
pub(crate) mod delve;
mod demonstrate;
pub(crate) mod devour;
pub mod dredge;
mod echo;
pub(crate) mod enter_asks;
mod epic;
mod evoke;
mod exalted;
mod fabricate;
mod fading;
mod fear;
mod first_strike;
mod flanking;
mod flying;
mod frenzy;
mod graft;
mod gravestorm;
mod haste;
mod haunt;
mod hexproof;
mod hideaway;
mod horsemanship;
mod indestructible;
mod infect;
mod intimidate;
mod landwalk;
mod lifelink;
mod living_weapon;
mod madness;
mod menace;
mod mentor;
mod miracle;
mod modular;
mod morph;
mod offering;
mod persist;
mod poisonous;
mod protection;
mod provoke;
mod prowl;
mod question;
mod rampage;
mod rebound;
mod recover;
pub(crate) mod replicate;
mod retrace;
mod riot;
mod ripple;
mod shadow;
mod shorthand;
pub(crate) mod soulbond;
mod soulshift;
mod spectacle;
pub mod splice;
mod split_second;
mod storm;
mod sunburst;
pub(crate) mod suspend;
mod trample;
mod umbra_armor;
mod undaunted;
mod unearth;
mod unleash;
mod vanishing;
mod vigilance;

pub use as_though::can_be_ignored;
pub use banding::BandRule;
pub(crate) use changeling::{add_every_creature_type, with_every_creature_type};
pub(crate) use cumulative_upkeep::{cost_times, payable_in_the_upkeep};
pub use deathtouch::has_deathtouch;
pub use fear::can_block_fear;
pub use first_strike::{has_first_strike_damage, has_regular_combat_damage};
pub use flying::can_block;
pub use haste::can_attack;
pub use hexproof::{is_hexproof_against, is_untargetable_by};
pub use horsemanship::can_block_horsemanship;
pub use indestructible::is_indestructible;
pub use intimidate::can_block_intimidate;
pub use landwalk::landwalk_stops_blocks;
pub use lifelink::has_lifelink;
pub use menace::min_blockers;
pub use protection::Source;
pub use shadow::can_block_shadow;
use shorthand::{as_enters, at_your_upkeep, counters_as_enters, dies, event_trigger, when_cast};
pub(crate) use shorthand::{static_ability, triggered_abilities};
pub use trample::{has_trample, has_trample_over_planeswalkers};
pub(crate) use unleash::stops_blocks as unleash_stops_blocks;
pub use vigilance::taps_on_attack;

use crate::continuous::ComputedAbility;
use mtg_ir::Ability;
use mtg_ir::keyword::{KeywordAbility, KeywordId};

pub(crate) fn is_keyword(ability: &Ability, kind: KeywordId) -> bool {
    match ability {
        Ability::KeywordWith(keyword) => keyword.kind.is_a(kind),
        Ability::Activated { keyword, .. } => keyword.is_some_and(|keyword| keyword.is_a(kind)),
        _ => false,
    }
}

pub fn keyword_abilities(
    abilities: &[ComputedAbility],
    kind: KeywordId,
) -> impl Iterator<Item = &KeywordAbility> {
    abilities
        .iter()
        .filter_map(move |entry| match &entry.ability {
            Ability::KeywordWith(ka) if ka.kind == kind => Some(ka),
            _ => None,
        })
}
