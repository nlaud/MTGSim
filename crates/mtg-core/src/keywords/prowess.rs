use mtg_ir::card_type::CardType;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::ObjRef;
use mtg_ir::trigger::{EventPattern, PlayerFilter, TriggeredAbility};

pub(super) fn trigger() -> TriggeredAbility {
    super::event_trigger(
        EventPattern::SpellCast {
            filter: Filter::Not(Box::new(Filter::HasType(CardType::Creature))),
            caster: PlayerFilter::You,
            order: None,
            from_zone: None,
        },
        vec![Effect::ContinuousMod {
            affected: Affected::Ref(ObjRef::Source),
            power_mod: 1,
            toughness_mod: 1,
            keywords: Vec::new(),
        }],
    )
}
