use crate::qty::Qty;
use mtg_ir::Ability;
use mtg_ir::ability::StaticAbility;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::{KeywordAbility, KeywordId};
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::replacement::{ReplacementEffect, ReplacementKind};
use mtg_ir::trigger::{
    Condition, EventPattern, PlayerFilter, StepPattern, Trigger, TriggerZones, TriggeredAbility,
};
use mtg_ir::zone::ZoneKind;
use std::borrow::Cow;

fn number(keyword: &KeywordAbility) -> Value {
    keyword.value.clone().unwrap_or(Value::Fixed(Qty::ONE))
}

pub(super) fn as_enters(kind: ReplacementKind, condition: Option<Condition>) -> StaticAbility {
    StaticAbility {
        filter: Filter::SelfRef,
        modifications: Vec::new(),
        condition: None,
        replacement: Some(ReplacementEffect {
            kind,
            is_self: true,
            condition,
        }),
    }
}

pub(super) fn event_trigger(event: EventPattern, effects: Vec<Effect>) -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Event {
            event,
            one_or_more: false,
        },
        effects,
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in: None,
    }
}

pub(super) fn dies(effects: Vec<Effect>) -> TriggeredAbility {
    let died = EventPattern::ZoneChange {
        filter: Filter::SelfRef,
        from: Some(ZoneKind::Battlefield),
        to: Some(ZoneKind::Graveyard),
    };
    event_trigger(died, effects)
}

pub(super) fn at_your_upkeep(
    effects: Vec<Effect>,
    intervening_if: Option<Condition>,
) -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Phase {
            step: StepPattern::BeginningOfUpkeep,
            whose: PlayerFilter::You,
        },
        effects,
        optional: false,
        intervening_if,
        limit: None,
        functions_in: None,
    }
}

pub(super) fn counters_as_enters(counter: CounterKind, count: Value) -> StaticAbility {
    as_enters(
        ReplacementKind::EntersWithCounters {
            filter: None,
            counter,
            count,
        },
        None,
    )
}

pub(super) fn when_cast(effects: Vec<Effect>) -> TriggeredAbility {
    TriggeredAbility {
        functions_in: Some(TriggerZones::Only(ZoneKind::Stack)),
        ..event_trigger(
            EventPattern::SpellCast {
                filter: Filter::SelfRef,
                caster: PlayerFilter::You,
                order: None,
                from_zone: None,
            },
            effects,
        )
    }
}

pub(crate) fn triggered_abilities(
    ability: &Ability,
) -> impl Iterator<Item = Cow<'_, TriggeredAbility>> {
    let (printed, of_keyword) = match ability {
        Ability::Triggered(trigger) => (Some(Cow::Borrowed(trigger)), Vec::new()),
        Ability::KeywordWith(keyword) => (None, triggers_of(keyword)),
        _ => (None, Vec::new()),
    };
    printed
        .into_iter()
        .chain(of_keyword.into_iter().map(Cow::Owned))
}

fn triggers_of(keyword: &KeywordAbility) -> Vec<TriggeredAbility> {
    let trigger = match keyword.kind {
        KeywordId::Flanking => super::flanking::trigger(),
        KeywordId::Provoke => super::provoke::trigger(),
        KeywordId::Haunt => super::haunt::trigger(),
        KeywordId::Storm => super::storm::trigger(),
        KeywordId::Replicate | KeywordId::Conspire | KeywordId::Casualty => {
            super::replicate::trigger()
        }
        KeywordId::Cascade => super::cascade::trigger(),
        KeywordId::Evoke => super::evoke::trigger(),
        KeywordId::Gravestorm => super::gravestorm::trigger(),
        KeywordId::Modular => super::modular::trigger(),
        KeywordId::Graft => super::graft::trigger(),
        KeywordId::Rampage => super::rampage::trigger(number(keyword)),
        KeywordId::Bushido => super::bushido::trigger(number(keyword)),
        KeywordId::Soulshift => super::soulshift::trigger(number(keyword)),
        KeywordId::Frenzy => super::frenzy::trigger(number(keyword)),
        KeywordId::Poisonous => super::poisonous::trigger(number(keyword)),
        KeywordId::CumulativeUpkeep => super::cumulative_upkeep::trigger(&keyword.cost),
        KeywordId::Echo => super::echo::trigger(&keyword.cost),
        KeywordId::Recover => super::recover::trigger(&keyword.cost),
        KeywordId::Fading => super::fading::trigger(),
        KeywordId::Impending => super::impending::trigger(),
        KeywordId::Evolve => super::evolve::trigger(),
        KeywordId::Extort => super::extort::trigger(),
        KeywordId::Dethrone => super::dethrone::trigger(),
        KeywordId::Prowess => super::prowess::trigger(),
        KeywordId::Exploit => super::exploit::trigger(),
        KeywordId::Renown => super::renown::trigger(number(keyword)),
        KeywordId::Ingest => super::ingest::trigger(),
        KeywordId::Myriad => super::myriad::trigger(),
        KeywordId::Melee => super::melee::trigger(),
        KeywordId::Ripple => super::ripple::trigger(number(keyword)),
        KeywordId::Hideaway => super::hideaway::trigger(number(keyword)),
        KeywordId::Persist => super::persist::trigger(CounterKind::M1M1),
        KeywordId::Undying => super::persist::trigger(CounterKind::P1P1),
        KeywordId::Exalted => super::exalted::trigger(),
        KeywordId::Annihilator => super::annihilator::trigger(number(keyword)),
        KeywordId::BattleCry => super::battle_cry::trigger(),
        KeywordId::Fabricate => super::fabricate::trigger(number(keyword)),
        KeywordId::Afflict => super::afflict::trigger(number(keyword)),
        KeywordId::Afterlife => super::afterlife::trigger(number(keyword)),
        KeywordId::Mentor => super::mentor::trigger(),
        KeywordId::Demonstrate => super::demonstrate::trigger(),
        KeywordId::LivingWeapon => super::living_weapon::trigger(),
        KeywordId::ForMirrodin => super::for_mirrodin::trigger(),
        KeywordId::Decayed => super::decayed::trigger(),
        KeywordId::Training => super::training::trigger(),
        KeywordId::Ravenous => super::ravenous::trigger(),
        KeywordId::Squad => super::squad::trigger(),
        KeywordId::Offspring => super::offspring::trigger(),
        KeywordId::Mobilize => super::mobilize::trigger(number(keyword)),
        KeywordId::JobSelect => super::job_select::trigger(),
        KeywordId::Firebending => super::firebending::trigger(number(keyword)),
        KeywordId::Increment => super::increment::trigger(),
        KeywordId::Gift => return super::gift::trigger(keyword).into_iter().collect(),
        KeywordId::Champion => return super::champion::triggers(keyword),
        KeywordId::Partner => return super::partner::triggers(keyword),
        KeywordId::Suspend => return super::suspend::triggers(),
        KeywordId::Soulbond => return super::soulbond::triggers(),
        KeywordId::Vanishing => return super::vanishing::triggers(),
        _ => return Vec::new(),
    };
    vec![trigger]
}

pub(crate) fn continuous_ability(ability: &Ability) -> Option<Cow<'_, StaticAbility>> {
    match ability {
        Ability::Static(ability) => Some(Cow::Borrowed(ability)),
        Ability::KeywordWith(keyword) => match keyword.kind {
            KeywordId::Dash => Some(super::dash::haste()),
            KeywordId::Decayed => Some(super::decayed::cant_block()),
            KeywordId::Impending => Some(super::impending::is_no_creature()),
            KeywordId::LivingMetal => Some(super::living_metal::creature_in_your_turn()),
            _ => None,
        }
        .map(Cow::Owned),
        _ => None,
    }
}

pub(crate) fn static_ability(ability: &Ability) -> Option<Cow<'_, StaticAbility>> {
    match ability {
        Ability::Static(ability) => Some(Cow::Borrowed(ability)),
        Ability::KeywordWith(keyword) => match keyword.kind {
            KeywordId::Fading => Some(super::fading::enters_with(number(keyword))),
            KeywordId::Impending => Some(super::impending::enters_with(number(keyword))),
            KeywordId::Vanishing => {
                return keyword
                    .value
                    .clone()
                    .map(|count| Cow::Owned(super::vanishing::enters_with(count)));
            }
            KeywordId::Graft => Some(super::graft::enters_with(number(keyword))),
            KeywordId::Absorb => Some(super::absorb::prevention(number(keyword))),
            KeywordId::Amplify => Some(super::amplify::enters_with(number(keyword))),
            KeywordId::Tribute => Some(super::tribute::enters_with(number(keyword))),
            KeywordId::Devour => Some(super::devour::enters_with(
                keyword.quality.as_ref(),
                number(keyword),
            )),
            KeywordId::Modular => Some(super::modular::enters_with(number(keyword))),
            KeywordId::Sunburst => Some(super::sunburst::enters_with()),
            KeywordId::Ravenous => Some(super::ravenous::enters_with()),
            KeywordId::Bloodthirst => Some(super::bloodthirst::enters_with(number(keyword))),
            _ => None,
        }
        .map(Cow::Owned),
        _ => None,
    }
}
