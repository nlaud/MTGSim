use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{ObjRef, PlayerRef};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};

pub(super) fn trigger() -> TriggeredAbility {
    let theirs = Filter::And(vec![
        Filter::HasType(CardType::Creature),
        Filter::ControlledBy(Box::new(PlayerRef::DefendingPlayer(ObjRef::Source))),
    ]);
    let attacks = EventPattern::Attacks {
        filter: Filter::SelfRef,
        alone: false,
    };
    TriggeredAbility {
        optional: true,
        ..super::event_trigger(
            attacks,
            vec![
                Effect::Continuous {
                    affected: Affected::Target(TargetSpec::single(TargetFilter::Permanent(theirs))),
                    modifications: vec![ContinuousModification::BlocksSourceIfAble],
                    duration: EffectDuration::UntilEndOfCombat,
                },
                Effect::Untap {
                    target: Affected::Ref(ObjRef::Target(0)),
                },
            ],
        )
    }
}
