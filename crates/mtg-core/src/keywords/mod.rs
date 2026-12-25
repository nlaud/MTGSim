mod absorb;
mod affinity;
mod afflict;
mod afterlife;
pub(crate) mod aftermath;
mod among;
mod amplify;
mod annihilator;
mod as_though;
mod ascend;
pub(crate) mod assist;
mod aura_swap;
mod awaken;
mod backup;
mod banding;
pub(crate) mod bargain;
mod battle_cry;
mod beam_me_up;
mod bestow;
pub(crate) mod blitz;
mod bloodthirst;
mod bushido;
pub(crate) mod cascade;
pub(crate) mod casualty;
mod champion;
mod changeling;
mod cipher;
pub(crate) mod compleated;
pub(crate) mod conspire;
mod convoke;
mod craft;
pub mod crew;
mod cumulative_upkeep;
mod dash;
pub(crate) mod daybound;
mod deathtouch;
mod decayed;
pub(crate) mod delve;
mod demonstrate;
mod dethrone;
pub(crate) mod devour;
pub(crate) mod disturb;
pub mod dredge;
mod echo;
pub(crate) mod emerge;
pub(crate) mod enlist;
pub(crate) mod enter_asks;
mod epic;
pub(crate) mod escalate;
mod escape;
mod evoke;
mod evolve;
mod exalted;
mod exploit;
mod extort;
mod fabricate;
mod fading;
mod fear;
mod firebending;
mod first_strike;
mod flanking;
mod flying;
mod for_mirrodin;
pub(crate) mod foretell;
mod freerunning;
mod frenzy;
pub(crate) mod gift;
mod graft;
mod gravestorm;
pub(crate) mod harmonize;
mod haste;
mod haunt;
mod hexproof;
mod hideaway;
mod horsemanship;
mod impending;
mod increment;
mod indestructible;
mod infect;
mod ingest;
mod intimidate;
mod job_select;
mod jump_start;
mod landwalk;
mod lifelink;
mod living_metal;
mod living_weapon;
mod madness;
mod mayhem;
mod melee;
mod menace;
mod mentor;
mod miracle;
mod mobilize;
mod modular;
mod morph;
pub(crate) mod myriad;
mod offering;
mod offspring;
mod only_once;
mod paradigm;
mod partner;
mod persist;
pub(crate) mod plot;
mod poisonous;
mod protection;
mod provoke;
mod prowess;
mod prowl;
mod question;
mod rampage;
mod ravenous;
mod rebound;
mod reconfigure;
mod recover;
mod renown;
pub(crate) mod replicate;
mod retrace;
mod riot;
mod ripple;
pub(crate) mod saddle;
mod shadow;
mod shorthand;
mod skulk;
pub(crate) mod sneak;
pub(crate) mod soulbond;
mod soulshift;
mod spectacle;
pub mod splice;
mod split_second;
pub(crate) mod squad;
pub(crate) mod stack_text;
mod storied;
mod storm;
mod sunburst;
pub(crate) mod suspend;
pub(crate) mod teamwork;
mod token_of_card;
mod toxic;
mod training;
mod trample;
pub(crate) mod tribute;
mod umbra_armor;
mod undaunted;
mod unearth;
mod unleash;
mod vanishing;
mod vigilance;
mod warp;
pub(crate) mod web_slinging;

pub use as_though::can_be_ignored;
pub use banding::BandRule;
pub(crate) use bestow::{bestow, bestowed_face};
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
pub(crate) use shorthand::{continuous_ability, static_ability, triggered_abilities};
pub use skulk::can_block_skulk;
pub use trample::{has_trample, has_trample_over_planeswalkers};
pub(crate) use unleash::stops_blocks as unleash_stops_blocks;
pub use vigilance::taps_on_attack;

use crate::continuous::ComputedAbility;
use crate::decision::DecisionError;
use mtg_ir::Ability;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::keyword::{KeywordAbility, KeywordForm, KeywordId};

pub(crate) fn is_keyword(ability: &Ability, kind: KeywordId) -> bool {
    match ability {
        Ability::KeywordWith(keyword) => keyword.kind.is_a(kind),
        Ability::Activated { keyword, .. } => keyword.is_some_and(|keyword| keyword.is_a(kind)),
        _ => false,
    }
}

pub(crate) fn token_with_working_keywords(
    mut token: crate::catalog::TokenDef,
) -> Result<crate::catalog::TokenDef, DecisionError> {
    let named: Vec<KeywordId> = token
        .abilities
        .iter()
        .filter_map(|ability| match ability {
            Ability::Keyword(kind) => Some(*kind),
            _ => None,
        })
        .chain(token.keywords.iter().copied())
        .collect();
    let needs_more = |kind: &KeywordId| {
        !matches!(
            kind.form(),
            KeywordForm::Plain
                | KeywordForm::Stacking
                | KeywordForm::PlainOrFrom
                | KeywordForm::OptionalCost
                | KeywordForm::OptionalValue
                | KeywordForm::Own
        )
    };
    if let Some(kind) = named.iter().find(|kind| needs_more(kind)) {
        return Err(DecisionError::InvalidDecision(format!(
            "A token with {} must also give its number, cost or quality",
            kind.name()
        )));
    }
    let stacks = |kind: KeywordId| kind.form() == KeywordForm::Stacking;
    token
        .abilities
        .retain(|ability| !matches!(ability, Ability::Keyword(kind) if stacks(*kind)));
    token.keywords.retain(|kind| !stacks(*kind));
    for kind in named.into_iter().filter(|kind| stacks(*kind)) {
        token
            .abilities
            .push(Ability::KeywordWith(KeywordAbility::with_cost(
                kind,
                Vec::new(),
            )));
    }
    Ok(token)
}

pub(crate) fn gained_from_a_counter(keyword: KeywordId) -> ContinuousModification {
    if keyword.form() == KeywordForm::Stacking {
        ContinuousModification::AddAbility(Box::new(Ability::KeywordWith(
            KeywordAbility::with_cost(keyword, Vec::new()),
        )))
    } else {
        ContinuousModification::AddKeyword(keyword)
    }
}

pub(crate) fn unprinted_trigger_text(ability: &Ability) -> Option<String> {
    let text = match ability {
        Ability::Triggered(trigger) if dash::returns(trigger) => {
            "Dash: this creature returns to its owner's hand."
        }
        Ability::Triggered(trigger) if paradigm::casts_a_copy(trigger) => {
            "Paradigm: you may cast a free copy of this exiled spell."
        }
        Ability::Triggered(trigger) if rebound::casts_again(trigger) => {
            "Rebound: you may cast this card from exile for free."
        }
        Ability::Triggered(trigger) if myriad::exiles_the_tokens(trigger) => {
            "Myriad: exile the tokens."
        }
        Ability::Triggered(trigger) if unearth::exiles(trigger) => "Unearth: exile this creature.",
        Ability::Triggered(trigger) if warp::exiles(trigger) => {
            "Warp: exile this permanent. Its owner may cast it on a later turn."
        }
        Ability::Triggered(trigger) if blitz::text_of(trigger).is_some() => {
            blitz::text_of(trigger)?
        }
        Ability::Triggered(trigger) if token_of_card::sacrifices_the_tokens(trigger) => {
            "Sacrifice the tokens that this card made."
        }
        Ability::Triggered(trigger) if decayed::sacrifices(trigger) => {
            "Decayed: sacrifice this creature."
        }
        _ if enlist::enlists(ability) => {
            "Enlist: this creature gets +X/+0 until end of turn, where X is the tapped creature's power."
        }
        _ if cipher::casts_the_encoded_card(ability) => {
            "Cipher: cast a copy of the encoded card for free."
        }
        Ability::Triggered(trigger) => {
            return stack_text::of_a_cast(trigger).or_else(|| stack_text::of_unprinted(trigger));
        }
        _ => return None,
    };
    Some(text.to_string())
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
