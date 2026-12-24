use crate::qty::Qty;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{Cmp, ObjProperty, ObjRef, Value};
use mtg_ir::trigger::{Condition, EventPattern, PlayerFilter, TriggeredAbility};

pub(super) fn trigger() -> TriggeredAbility {
    let is_a_creature = Condition::YouControl(Filter::And(vec![
        Filter::SelfRef,
        Filter::HasType(CardType::Creature),
    ]));
    TriggeredAbility {
        intervening_if: Some(Condition::All(vec![
            is_a_creature,
            Condition::Not(Box::new(Condition::All(vec![
                spent_no_more_than(ObjProperty::Power),
                spent_no_more_than(ObjProperty::Toughness),
            ]))),
        ])),
        ..super::event_trigger(
            EventPattern::SpellCast {
                filter: Filter::And(Vec::new()),
                caster: PlayerFilter::You,
                order: None,
                from_zone: None,
            },
            vec![Effect::KeywordCounters {
                keyword: KeywordId::Increment,
                count: Value::Fixed(Qty::ONE),
            }],
        )
    }
}

fn spent_no_more_than(prop: ObjProperty) -> Condition {
    Condition::Compare {
        lhs: Value::Property {
            of: ObjRef::Triggering,
            prop: ObjProperty::ManaSpentToCast,
        },
        cmp: Cmp::LessOrEqual,
        rhs: Value::Property {
            of: ObjRef::Source,
            prop,
        },
    }
}
