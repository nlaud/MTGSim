use mtg_ir::Qty;
use mtg_ir::ability::Ability;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::Value;
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::Condition;

fn target_land_you_control() -> TargetSpec {
    TargetSpec::single(TargetFilter::Permanent(Filter::And(vec![
        Filter::HasType(CardType::Land),
        Filter::Controller(TargetController::You),
    ])))
}

pub(crate) fn add_awaken_effect(abilities: &mut [Ability]) {
    let awakened: Vec<Effect> = abilities
        .iter()
        .filter_map(|ability| match ability {
            Ability::KeywordWith(keyword) if keyword.kind == KeywordId::Awaken => {
                Some(Effect::Conditional {
                    condition: Condition::WasCastFor(KeywordId::Awaken),
                    effects: vec![Effect::Awaken {
                        target: target_land_you_control(),
                        count: keyword.value.clone().unwrap_or(Value::Fixed(Qty::ONE)),
                    }],
                })
            }
            _ => None,
        })
        .collect();
    let last_spell = abilities
        .iter_mut()
        .rev()
        .find_map(|ability| match ability {
            Ability::Spell(effects) => Some(effects),
            _ => None,
        });
    if let Some(effects) = last_spell {
        effects.extend(awakened);
    }
}
