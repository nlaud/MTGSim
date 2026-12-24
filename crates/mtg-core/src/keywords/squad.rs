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
    let paid_kind = |entry: &ComputedAbility| match &entry.ability {
        Ability::KeywordWith(keyword) if makes_copies_when_paid(keyword.kind) => Some(keyword.kind),
        _ => None,
    };
    let kind = paid_kind(abilities.get(index)?)?;
    let instance = abilities[..index]
        .iter()
        .filter(|entry| paid_kind(entry) == Some(kind))
        .count();
    Some(super::replicate::times_paid(permanent, kind, instance))
}

pub(crate) const fn makes_copies_when_paid(keyword: KeywordId) -> bool {
    matches!(keyword, KeywordId::Squad | KeywordId::Offspring)
}
