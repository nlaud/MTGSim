use mtg_ir::ability::StaticAbility;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::Value;
use mtg_ir::replacement::{DamageModification, ReplacementKind};
use mtg_ir::trigger::DamageTargetFilter;

pub(super) fn prevention(amount: Value) -> StaticAbility {
    super::as_enters(
        ReplacementKind::Damage {
            source_filter: None,
            target_filter: Some(DamageTargetFilter::Creature(Some(Filter::SelfRef))),
            is_combat: None,
            modification: DamageModification::Reduce(amount),
        },
        None,
    )
}
