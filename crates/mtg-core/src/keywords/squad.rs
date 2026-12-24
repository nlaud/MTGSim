use crate::continuous::ComputedAbility;
use crate::object::ObjectState;
use mtg_ir::Ability;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{PlayerRef, Value};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

pub(super) fn trigger() -> TriggeredAbility {
    super::event_trigger(
        EventPattern::ZoneChange {
            filter: Filter::SelfRef,
            from: None,
            to: Some(ZoneKind::Battlefield),
        },
        vec![Effect::CreateTokenCopyOfSource {
            count: Value::X,
            exceptions: Vec::new(),
            player: PlayerRef::You,
        }],
    )
}

pub(crate) fn times_paid(
    permanent: &ObjectState,
    abilities: &[ComputedAbility],
    index: usize,
) -> Option<u32> {
    let is_squad = |entry: &ComputedAbility| matches!(&entry.ability, Ability::KeywordWith(keyword) if keyword.kind == KeywordId::Squad);
    if !abilities.get(index).is_some_and(is_squad) {
        return None;
    }
    let instance = abilities[..index]
        .iter()
        .filter(|entry| is_squad(entry))
        .count();
    Some(super::replicate::times_paid(
        permanent,
        KeywordId::Squad,
        instance,
    ))
}
