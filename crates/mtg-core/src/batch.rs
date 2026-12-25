use crate::game::Game;
use crate::object::{Group, ObjectKind, TargetChoice};
use mtg_ir::card_type::CardType;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::mentions::{Variant, mentions};
use mtg_ir::obj_ref::{CounterKind, ObjRef, Value};
use mtg_ir::replacement::{ReplacementEffect, ReplacementKind};
use mtg_ir::trigger::{EventPattern, Trigger, TriggeredAbility};
use mtg_ir::{Ability, ContinuousModification, Filter, ZoneKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatchClass {
    GainLife,
    LoseLife,
    DealDamage,
    CreateToken,
    PutCounters,
    Pump,
    DrawCards,
    AddMana,
}

fn value_is_static(v: &Value) -> bool {
    match v {
        Value::Fixed(_) | Value::X => true,
        Value::Sum(a, b) | Value::Product(a, b) | Value::Difference(a, b) => {
            value_is_static(a) && value_is_static(b)
        }
        _ => false,
    }
}

pub fn classify_effect(eff: &Effect, targets: &[TargetChoice]) -> Option<BatchClass> {
    match eff {
        Effect::GainLife { amount, .. } if value_is_static(amount) => Some(BatchClass::GainLife),
        Effect::LoseLife { amount, .. } if value_is_static(amount) => Some(BatchClass::LoseLife),
        Effect::DealDamage { target, amount }
            if value_is_static(amount)
                && match target {
                    Affected::Players(_) => true,
                    Affected::Target(_) => {
                        targets.iter().all(|t| matches!(t, TargetChoice::Player(_)))
                    }
                    Affected::Filtered(_) | Affected::Chosen(_) | Affected::Ref(_) => false,
                } =>
        {
            Some(BatchClass::DealDamage)
        }
        Effect::CreateToken { count, .. } if value_is_static(count) => {
            Some(BatchClass::CreateToken)
        }
        Effect::CreateTokenCopyOfSource {
            count, exceptions, ..
        } if value_is_static(count) && exceptions.is_empty() => Some(BatchClass::CreateToken),
        Effect::PutCounters {
            target: Affected::Target(_) | Affected::Ref(ObjRef::Source | ObjRef::Triggering),
            counter,
            count,
        } if value_is_static(count) && *counter != CounterKind::M1M1 => {
            Some(BatchClass::PutCounters)
        }
        Effect::ContinuousMod {
            affected: Affected::Ref(ObjRef::Source | ObjRef::Triggering),
            toughness_mod: 0..,
            ..
        } => Some(BatchClass::Pump),
        Effect::Draw { count, .. } if value_is_static(count) => Some(BatchClass::DrawCards),
        Effect::AddMana {
            mana: ManaProduction::Fixed(_),
            ..
        } => Some(BatchClass::AddMana),
        _ => None,
    }
}

fn pattern_watches(pattern: &EventPattern, class: BatchClass) -> bool {
    match class {
        BatchClass::GainLife => matches!(pattern, EventPattern::LifeGained { .. }),
        BatchClass::LoseLife => matches!(pattern, EventPattern::LifeLost { .. }),
        BatchClass::DealDamage => matches!(
            pattern,
            EventPattern::DealsDamage { .. } | EventPattern::DealtDamage { .. }
        ),
        BatchClass::CreateToken => matches!(
            pattern,
            EventPattern::TokenCreated { .. }
                | EventPattern::ZoneChange {
                    from: None,
                    to: None | Some(ZoneKind::Battlefield),
                    ..
                }
        ),
        BatchClass::PutCounters => matches!(pattern, EventPattern::CounterAdded { .. }),
        BatchClass::DrawCards => matches!(pattern, EventPattern::DrawCard { .. }),
        BatchClass::AddMana | BatchClass::Pump => false,
    }
}

#[derive(Clone, Copy)]
struct NewTokens<'a> {
    types: &'a [Vec<CardType>],
    may_be_copies_of_watcher: bool,
}

/// Whether the filter rules out every one of these tokens: a landfall ability does so for creature
/// tokens, and "when this creature enters" does so for all but a copy of that creature.
fn asks_for_another_object(filter: &Filter, tokens: NewTokens<'_>) -> bool {
    match filter {
        Filter::SelfRef => !tokens.may_be_copies_of_watcher,
        Filter::HasType(wanted) => tokens.types.iter().all(|types| !types.contains(wanted)),
        Filter::And(parts) => parts
            .iter()
            .any(|part| asks_for_another_object(part, tokens)),
        _ => false,
    }
}

fn token_types(game: &Game, group: &Group, effects: &[Effect]) -> Option<Vec<Vec<CardType>>> {
    let changes_types = [
        Variant::of(&ContinuousModification::AddType(CardType::Land)),
        Variant::of(&ContinuousModification::SetType(CardType::Land)),
    ];
    let on_battlefield = || game.battlefield.groups.iter();
    if mentions(&game.continuous_effects, &changes_types)
        || on_battlefield().any(|g| {
            (&game.abilities_in_play(g))
                .into_iter()
                .any(|ability| mentions(ability, &changes_types))
        })
    {
        return None;
    }
    let mut found = Vec::new();
    for effect in effects {
        match effect {
            Effect::CreateToken { card_types, .. } => {
                let mut types = card_types.clone();
                types.extend([CardType::Creature, CardType::Artifact]);
                found.push(types);
            }
            Effect::CreateTokenCopyOfSource { .. } => {
                let ObjectKind::Ability(ability) = &group.state.kind else {
                    return None;
                };
                let source = game.battlefield.find(ability.source_group_id)?;
                found.push(game.compute_characteristics(source).card_types.clone());
            }
            _ => {}
        }
    }
    Some(found)
}

/// Whether the effect applies only to the permanent that has it, as that permanent enters or turns
/// over: on the battlefield it no longer changes what the abilities on the stack do.
fn only_as_it_enters(replacement: &ReplacementEffect) -> bool {
    match &replacement.kind {
        ReplacementKind::EntersTapped { filter }
        | ReplacementKind::EntersWithCounters { filter, .. } => {
            replacement.is_self || *filter == Some(Filter::SelfRef)
        }
        ReplacementKind::Amplify { .. }
        | ReplacementKind::Tribute { .. }
        | ReplacementKind::Devour { .. }
        | ReplacementKind::Sunburst
        | ReplacementKind::BecomesDay
        | ReplacementKind::AsTurnedFaceUp { .. }
        | ReplacementKind::AsTurnedFaceUpAttach { .. }
        | ReplacementKind::AsTransformsGetEmblem { .. }
        | ReplacementKind::AsEntersChoose { .. }
        | ReplacementKind::EntersAsCopy { .. } => true,
        _ => false,
    }
}

fn trigger_blocks(
    ta: &TriggeredAbility,
    classes: &[BatchClass],
    tokens: Option<NewTokens<'_>>,
) -> bool {
    if ta.limit.is_some() || ta.intervening_if.is_some() {
        return true;
    }
    match &ta.trigger {
        Trigger::State(_) => true,
        Trigger::Event { event, .. } => {
            let other_object = matches!(
                (event, tokens),
                (EventPattern::ZoneChange { filter, .. }, Some(tokens))
                    if asks_for_another_object(filter, tokens)
            );
            !other_object && classes.iter().any(|c| pattern_watches(event, *c))
        }
        Trigger::Phase { .. } | Trigger::VenturedIntoRoom => false,
    }
}

/// Permanent spells of a pile resolve one at a time: the abilities of the first one that enters are
/// on the stack before the next one enters (rule 608.3a).
fn stack_effects(game: &Game, group: &Group) -> Option<Vec<Effect>> {
    match &group.state.kind {
        ObjectKind::Ability(ab) => Some(ab.effects.clone()),
        ObjectKind::Card(card_id) => {
            let def = game.catalog.peek(card_id)?;
            if def.is_permanent() {
                return None;
            }
            Some(def.face.spell_effects().into_iter().cloned().collect())
        }
        ObjectKind::Token(_) => None,
    }
}

pub fn can_batch_resolve(game: &Game, group: &Group) -> bool {
    group.qty <= crate::qty::Qty::ONE || can_batch_effects(game, group)
}

/// The copies of a legendary permanent leave again one at a time (rule 704.5j), and the abilities
/// of a source that left the battlefield are not among those that watch the copies enter.
fn source_can_be_copied_at_once(game: &Game, group: &Group) -> bool {
    let ObjectKind::Ability(ability) = &group.state.kind else {
        return false;
    };
    game.battlefield
        .find(ability.source_group_id)
        .is_some_and(|source| {
            !game
                .compute_characteristics(source)
                .supertypes
                .contains(&mtg_ir::card_type::SuperType::Legendary)
        })
}

pub(crate) fn can_batch_effects(game: &Game, group: &Group) -> bool {
    if let ObjectKind::Ability(ab) = &group.state.kind
        && matches!(&ab.ability, Some(Ability::Triggered(ta)) if ta.optional)
    {
        return false;
    }
    let Some(effects) = stack_effects(game, group) else {
        return false;
    };
    let mut classes = Vec::new();
    for eff in &effects {
        match classify_effect(eff, &group.state.targets) {
            Some(c) => classes.push(c),
            None => return false,
        }
    }

    for eff in &effects {
        if let Effect::Draw { count, player } = eff {
            let per = match count {
                Value::Fixed(q) => q.clone(),
                _ => return false,
            };
            let total = &per * &group.qty;
            let controller = group.state.controller.0;
            let seats = match player {
                mtg_ir::obj_ref::PlayerRef::You => vec![controller],
                _ => (0..game.players.len()).collect(),
            };
            if seats
                .iter()
                .any(|&s| game.players[s].library.total_count() < total)
            {
                return false;
            }
        }
    }

    let copies_source = |eff: &Effect| matches!(eff, Effect::CreateTokenCopyOfSource { .. });
    if effects.iter().any(copies_source) && !source_can_be_copied_at_once(game, group) {
        return false;
    }

    let copied = match &group.state.kind {
        ObjectKind::Ability(ability) if effects.iter().any(copies_source) => {
            Some(ability.source_group_id)
        }
        _ => None,
    };

    if !game.replacement_effects.is_empty() {
        return false;
    }
    let tokens = if classes.contains(&BatchClass::CreateToken) {
        token_types(game, group, &effects)
    } else {
        None
    };
    let new_tokens = |may_be_copies_of_watcher| {
        tokens.as_deref().map(|types| NewTokens {
            types,
            may_be_copies_of_watcher,
        })
    };
    if game
        .delayed_triggers
        .iter()
        .any(|dt| trigger_blocks(&dt.ability, &classes, new_tokens(true)))
    {
        return false;
    }
    if game
        .granted_triggers
        .iter()
        .any(|gt| trigger_blocks(&gt.ability, &classes, new_tokens(true)))
    {
        return false;
    }
    for g in game
        .battlefield
        .groups
        .iter()
        .chain(game.stack.iter_top_to_bottom())
    {
        let Some(def) = game.get_card_def(&g.state.kind) else {
            continue;
        };
        for ab in &def.active_face(&g.state).abilities {
            match ab {
                ab if crate::keywords::triggered_abilities(ab)
                    .any(|ta| trigger_blocks(&ta, &classes, new_tokens(Some(g.id) == copied))) =>
                {
                    return false;
                }
                Ability::Static(s)
                    if s.replacement
                        .as_ref()
                        .is_some_and(|r| Some(g.id) == copied || !only_as_it_enters(r)) =>
                {
                    return false;
                }
                _ => {}
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::qty::Qty;
    use mtg_ir::obj_ref::PlayerRef;
    use mtg_ir::target::{TargetFilter, TargetSpec};

    #[test]
    fn batchable_effects_are_classified() {
        let gain = Effect::GainLife {
            amount: Value::Fixed(Qty::from(3)),
            player: PlayerRef::You,
        };
        let draw = Effect::Draw {
            count: Value::Fixed(Qty::from(1)),
            player: PlayerRef::You,
        };
        assert_eq!(classify_effect(&gain, &[]), Some(BatchClass::GainLife));
        assert_eq!(classify_effect(&draw, &[]), Some(BatchClass::DrawCards));
    }

    #[test]
    fn order_dependent_effects_are_not_batchable() {
        let destroy = Effect::Destroy {
            target: Affected::Target(TargetSpec::new(
                TargetFilter::Permanent(mtg_ir::Filter::HasType(
                    mtg_ir::card_type::CardType::Creature,
                )),
                1,
            )),
            cant_be_regenerated: false,
        };
        assert_eq!(classify_effect(&destroy, &[]), None);
        let gain = Effect::GainLife {
            amount: Value::CountMatching(mtg_ir::Filter::HasType(
                mtg_ir::card_type::CardType::Creature,
            )),
            player: PlayerRef::You,
        };
        assert_eq!(classify_effect(&gain, &[]), None);
    }
}
