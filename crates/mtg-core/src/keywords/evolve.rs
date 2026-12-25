use crate::qty::Qty;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::filter::{Filter, TargetController};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{Cmp, ObjProperty, ObjRef, Value};
use mtg_ir::trigger::{Condition, EventPattern, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn trigger() -> TriggeredAbility {
    let creature = Filter::HasType(CardType::Creature);
    TriggeredAbility {
        intervening_if: Some(Condition::All(vec![
            Condition::YouControl(Filter::And(vec![Filter::SelfRef, creature.clone()])),
            Condition::Not(Box::new(Condition::All(vec![
                is_no_greater(ObjProperty::Power),
                is_no_greater(ObjProperty::Toughness),
            ]))),
        ])),
        ..super::event_trigger(
            EventPattern::ZoneChange {
                filter: Filter::And(vec![creature, Filter::Controller(TargetController::You)]),
                from: None,
                to: Some(ZoneKind::Battlefield),
            },
            vec![Effect::KeywordCounters {
                keyword: KeywordId::Evolve,
                count: Value::Fixed(Qty::ONE),
            }],
        )
    }
}

fn is_no_greater(prop: ObjProperty) -> Condition {
    let of = |of| Value::Property {
        of,
        prop: prop.clone(),
    };
    Condition::Compare {
        lhs: of(ObjRef::Triggering),
        cmp: Cmp::LessOrEqual,
        rhs: of(ObjRef::Source),
    }
}
