use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::Value;
use mtg_ir::trigger::{
    Condition, DamageTargetFilter, EventPattern, PlayerFilter, TriggeredAbility,
};

pub(super) fn trigger(count: Value) -> TriggeredAbility {
    let renowned = Filter::And(vec![Filter::SelfRef, Filter::Renowned]);
    TriggeredAbility {
        intervening_if: Some(Condition::Not(Box::new(Condition::YouControl(renowned)))),
        ..super::event_trigger(
            EventPattern::DealsDamage {
                source: Filter::SelfRef,
                target: DamageTargetFilter::Player(PlayerFilter::Any),
                combat_only: true,
            },
            vec![Effect::KeywordCounters {
                keyword: KeywordId::Renown,
                count,
            }],
        )
    }
}
