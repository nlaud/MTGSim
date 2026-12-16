use crate::game::Game;
use crate::object::{Group, ObjectKind, TargetChoice};
use mtg_ir::Ability;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::mana_production::ManaProduction;
use mtg_ir::obj_ref::{CounterKind, ObjRef, Value};
use mtg_ir::trigger::{EventPattern, Trigger, TriggeredAbility};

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
                    Affected::Filtered(_) | Affected::Ref(_) => false,
                } =>
        {
            Some(BatchClass::DealDamage)
        }
        Effect::CreateToken { count, .. } if value_is_static(count) => {
            Some(BatchClass::CreateToken)
        }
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
        }
        | Effect::AddMana {
            mana: ManaProduction::CommanderColorIdentity { .. },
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
            EventPattern::TokenCreated { .. } | EventPattern::ZoneChange { .. }
        ),
        BatchClass::PutCounters => matches!(pattern, EventPattern::CounterAdded { .. }),
        BatchClass::DrawCards => matches!(pattern, EventPattern::DrawCard { .. }),
        BatchClass::AddMana | BatchClass::Pump => false,
    }
}

fn trigger_blocks(ta: &TriggeredAbility, classes: &[BatchClass]) -> bool {
    if ta.limit.is_some() || ta.intervening_if.is_some() {
        return true;
    }
    match &ta.trigger {
        Trigger::State(_) => true,
        Trigger::Event { event, .. } => classes.iter().any(|c| pattern_watches(event, *c)),
        Trigger::Phase { .. } | Trigger::VenturedIntoRoom => false,
    }
}

/// The effects of the abilities of a permanent spell that trigger when something enters the battlefield.
/// Spells of a pile enter one after the other, and the abilities of the first one resolve before the
/// next one enters, so the pile only enters together when those abilities do not care about the difference.
fn enters_triggers_effects(face: &mtg_ir::CardFace) -> Vec<Effect> {
    face.abilities
        .iter()
        .filter_map(|ab| match ab {
            Ability::Triggered(ta)
                if matches!(
                    &ta.trigger,
                    Trigger::Event {
                        event: EventPattern::ZoneChange {
                            to: Some(mtg_ir::ZoneKind::Battlefield),
                            ..
                        },
                        ..
                    }
                ) =>
            {
                Some(ta.effects.iter().cloned())
            }
            _ => None,
        })
        .flatten()
        .collect()
}

fn stack_effects(game: &Game, group: &Group) -> Option<Vec<Effect>> {
    match &group.state.kind {
        ObjectKind::Ability(ab) => Some(ab.effects.clone()),
        ObjectKind::Card(card_id) => {
            let def = game.catalog.peek(card_id)?;
            let is_aura = def.face.enchant_filter.is_some()
                || def
                    .face
                    .subtypes
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case("Aura"));
            if is_aura {
                return None;
            }
            if def.is_permanent() {
                Some(enters_triggers_effects(def.active_face(&group.state)))
            } else {
                Some(def.face.spell_effects().into_iter().cloned().collect())
            }
        }
        ObjectKind::Token(_) => None,
    }
}

pub fn can_batch_resolve(game: &Game, group: &Group) -> bool {
    group.qty <= crate::qty::Qty::ONE || can_batch_effects(game, group)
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

    if !game.replacement_effects.is_empty() {
        return false;
    }
    if game
        .delayed_triggers
        .iter()
        .any(|dt| trigger_blocks(&dt.ability, &classes))
    {
        return false;
    }
    if game
        .granted_triggers
        .iter()
        .any(|gt| trigger_blocks(&gt.ability, &classes))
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
                Ability::Triggered(ta) if trigger_blocks(ta, &classes) => return false,
                Ability::Static(s) if s.replacement.is_some() => return false,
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
