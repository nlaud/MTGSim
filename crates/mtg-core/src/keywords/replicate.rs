use crate::object::ObjectState;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{ObjRef, Value};
use mtg_ir::trigger::TriggeredAbility;

pub(super) fn trigger() -> TriggeredAbility {
    super::when_cast(vec![Effect::CopySpellTimes {
        target: Affected::Ref(ObjRef::Source),
        count: Value::X,
        choose_new_targets: true,
    }])
}

pub(crate) const fn copies_when_paid(keyword: KeywordId) -> bool {
    matches!(
        keyword,
        KeywordId::Replicate | KeywordId::Conspire | KeywordId::Casualty
    )
}

pub(crate) const fn is_paid_for_each_instance(keyword: KeywordId) -> bool {
    copies_when_paid(keyword) || super::squad::makes_copies_when_paid(keyword)
}

pub(crate) fn times_paid(spell: &ObjectState, keyword: KeywordId, instance: usize) -> u32 {
    spell
        .optional_costs_paid
        .iter()
        .filter(|paid| paid.keyword == keyword)
        .nth(instance)
        .map_or(0, |paid| paid.times)
}
