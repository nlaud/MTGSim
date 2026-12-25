use crate::qty::Qty;
use mtg_ir::ability::StaticAbility;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{CounterKind, ObjRef, Value};
use mtg_ir::replacement::ReplacementKind;
use mtg_ir::trigger::{Condition, PlayerFilter, StepPattern, Trigger, TriggeredAbility};

fn was_paid() -> Condition {
    Condition::WasCastFor(KeywordId::Impending)
}

fn still_impends() -> Condition {
    Condition::All(vec![
        was_paid(),
        Condition::HasCounter {
            target: ObjRef::Source,
            counter: CounterKind::Time,
        },
    ])
}

pub(super) fn enters_with(count: Value) -> StaticAbility {
    super::as_enters(
        ReplacementKind::EntersWithCounters {
            filter: None,
            counter: CounterKind::Time,
            count,
        },
        Some(was_paid()),
    )
}

pub(super) fn is_no_creature() -> StaticAbility {
    StaticAbility {
        filter: Filter::SelfRef,
        modifications: vec![ContinuousModification::RemoveType(CardType::Creature)],
        condition: Some(still_impends()),
        replacement: None,
    }
}

pub(super) fn trigger() -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Phase {
            step: StepPattern::BeginningOfEndStep,
            whose: PlayerFilter::You,
        },
        effects: vec![Effect::RemoveCounters {
            target: Affected::Ref(ObjRef::Source),
            counter: CounterKind::Time,
            count: Value::Fixed(Qty::ONE),
        }],
        optional: false,
        intervening_if: Some(still_impends()),
        limit: None,
        functions_in: None,
    }
}
