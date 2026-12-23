use crate::game::Game;
use crate::object::GroupId;
use crate::triggers::DelayedTrigger;
use crate::zone::ZoneId;
use mtg_ir::ability::StaticAbility;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::ObjRef;
use mtg_ir::trigger::{Condition, PlayerFilter, StepPattern, Trigger, TriggeredAbility};

pub(super) fn haste() -> StaticAbility {
    StaticAbility {
        filter: Filter::SelfRef,
        modifications: vec![ContinuousModification::AddKeyword(KeywordId::Haste)],
        condition: Some(Condition::WasCastFor(KeywordId::Dash)),
        replacement: None,
    }
}

fn return_to_hand() -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Phase {
            step: StepPattern::BeginningOfEndStep,
            whose: PlayerFilter::Any,
        },
        effects: vec![Effect::ReturnToHand {
            target: Affected::Ref(ObjRef::Triggering),
        }],
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in: None,
    }
}

pub(super) fn returns(trigger: &TriggeredAbility) -> bool {
    *trigger == return_to_hand()
}

impl Game {
    pub(crate) fn return_dashed_at_the_end_step(&mut self, permanent: GroupId, controller: usize) {
        let dashed = self
            .battlefield
            .find(permanent)
            .is_some_and(|group| group.state.cast_for == Some(KeywordId::Dash));
        if !dashed {
            return;
        }
        let id = self.gen_group_id().0;
        self.delayed_triggers.push(DelayedTrigger {
            object: self
                .snapshot_object(permanent, ZoneId::Battlefield)
                .map(Box::new),
            id,
            source: permanent,
            controller,
            ability: return_to_hand(),
            one_shot: true,
            until_end_of_turn: false,
            x_value: None,
            granter: None,
        });
    }
}
