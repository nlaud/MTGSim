use mtg_ir::ability::Ability;
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::trigger::Condition;

pub(crate) fn has_overload(abilities: &[Ability]) -> bool {
    abilities.iter().any(
        |ability| matches!(ability, Ability::KeywordWith(keyword) if keyword.kind == KeywordId::Overload),
    )
}

pub(crate) fn overloaded_text(oracle_text: &str) -> String {
    let mut text = String::with_capacity(oracle_text.len());
    for line in oracle_text.lines() {
        if line.starts_with("Overload ") {
            continue;
        }
        if !text.is_empty() {
            text.push('\n');
        }
        for (place, word) in line.split(' ').enumerate() {
            if place > 0 {
                text.push(' ');
            }
            text.push_str(match word {
                "target" => "each",
                "Target" => "Each",
                word => word,
            });
        }
    }
    text
}

pub(crate) fn join_overloaded(abilities: &mut [Ability], overloaded: Vec<Ability>) -> bool {
    let mut overloaded = overloaded.into_iter().filter_map(|ability| match ability {
        Ability::Spell(effects) => Some(effects),
        _ => None,
    });
    for ability in abilities {
        let Ability::Spell(effects) = ability else {
            continue;
        };
        let Some(instead) = overloaded.next() else {
            return false;
        };
        let cast_for_overload = Condition::WasCastFor(KeywordId::Overload);
        let as_printed = Effect::Conditional {
            condition: Condition::Not(Box::new(cast_for_overload.clone())),
            effects: std::mem::take(effects),
        };
        *effects = vec![
            as_printed,
            Effect::Conditional {
                condition: cast_for_overload,
                effects: instead,
            },
        ];
    }
    overloaded.next().is_none()
}
