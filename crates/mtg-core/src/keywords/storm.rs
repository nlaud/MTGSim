use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::{ObjRef, Value};
use mtg_ir::trigger::TriggeredAbility;

pub(super) fn trigger() -> TriggeredAbility {
    copy_for_each(Value::SpellsCastBefore)
}

pub(super) fn copy_for_each(count: Value) -> TriggeredAbility {
    super::when_cast(vec![Effect::CopySpellTimes {
        target: Affected::Ref(ObjRef::Source),
        count,
        choose_new_targets: true,
    }])
}
