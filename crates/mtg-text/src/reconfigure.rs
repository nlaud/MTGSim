use mtg_ir::KeywordId;
use mtg_ir::ability::{Ability, ActivationRestriction};
use mtg_ir::effect::Effect;
use mtg_ir::trigger::Condition;

pub(crate) fn unattach_ability(attach: &Ability) -> Option<Ability> {
    let Ability::Activated {
        costs,
        keyword: Some(KeywordId::Reconfigure),
        ..
    } = attach
    else {
        return None;
    };
    Some(Ability::Activated {
        costs: costs.clone(),
        effects: vec![Effect::Unattach],
        is_mana_ability: false,
        restrictions: vec![
            ActivationRestriction::SorcerySpeed,
            ActivationRestriction::OnlyIf(Box::new(Condition::Attached)),
        ],
        keyword: Some(KeywordId::Reconfigure),
    })
}

pub(crate) fn words(line: &str) -> [String; 2] {
    let cost = line
        .trim_end_matches('.')
        .trim_start_matches(|c: char| c.is_alphabetic())
        .trim_start_matches([' ', '-', '\u{2014}']);
    [
        format!("{cost}: Attach ~ to another creature you control."),
        format!("{cost}: Unattach ~."),
    ]
}
