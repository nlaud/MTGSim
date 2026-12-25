use mtg_ir::ability::StaticAbility;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::ObjRef;
use mtg_ir::trigger::{EventPattern, PlayerFilter, StepPattern, Trigger, TriggeredAbility};

pub(super) fn cant_block() -> StaticAbility {
    StaticAbility {
        filter: Filter::SelfRef,
        modifications: vec![ContinuousModification::CantBlock],
        condition: None,
        replacement: None,
    }
}

fn sacrifice() -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Phase {
            step: StepPattern::EndOfCombat,
            whose: PlayerFilter::Any,
        },
        effects: vec![Effect::Sacrifice {
            target: Affected::Ref(ObjRef::Triggering),
            by_its_controller: false,
        }],
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in: None,
    }
}

pub(super) fn sacrifices(trigger: &TriggeredAbility) -> bool {
    *trigger == sacrifice()
}

pub(super) fn trigger() -> TriggeredAbility {
    super::event_trigger(
        EventPattern::Attacks {
            filter: Filter::SelfRef,
            alone: false,
        },
        vec![Effect::CreateDelayedTrigger {
            ability: Box::new(sacrifice()),
            one_shot: true,
            until_end_of_turn: true,
        }],
    )
}
