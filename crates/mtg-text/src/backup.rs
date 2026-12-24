use mtg_ir::Qty;
use mtg_ir::ability::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::Value;
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{EventPattern, Trigger, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(crate) fn parse_backup_line(line: &str) -> Option<Vec<u64>> {
    line.trim_end_matches('.')
        .split(',')
        .map(|part| {
            let part = part.trim().to_lowercase();
            part.strip_prefix("backup ")?.trim().parse().ok()
        })
        .collect()
}

pub(crate) fn backup_ability(count: u64) -> Ability {
    let trigger = Trigger::Event {
        event: EventPattern::ZoneChange {
            filter: Filter::SelfRef,
            from: None,
            to: Some(ZoneKind::Battlefield),
        },
        one_or_more: false,
    };
    let effects = vec![Effect::Backup {
        target: TargetSpec::single(TargetFilter::Permanent(Filter::HasType(CardType::Creature))),
        count: Value::Fixed(Qty::from(count)),
        abilities: Vec::new(),
    }];
    let functions_in = crate::lower::infer_trigger_zones(&trigger, &effects, None);
    Ability::Triggered(TriggeredAbility {
        trigger,
        effects,
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in,
    })
}

fn is_backup(ability: &Ability) -> bool {
    matches!(ability, Ability::Triggered(trigger)
        if matches!(trigger.effects.as_slice(), [Effect::Backup { .. }]))
}

pub(crate) fn give_the_abilities_below(abilities: &mut [Ability]) {
    let mut below = Vec::new();
    for ability in abilities.iter_mut().rev() {
        if !is_backup(ability) {
            below.insert(0, ability.clone());
        } else if let Ability::Triggered(trigger) = ability
            && let [Effect::Backup { abilities, .. }] = trigger.effects.as_mut_slice()
        {
            *abilities = below.clone();
        }
    }
}
