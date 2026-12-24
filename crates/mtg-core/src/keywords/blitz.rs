use crate::card_abilities::KeywordCast;
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectState};
use crate::qty::Qty;
use crate::triggers::DelayedTrigger;
use crate::zone::ZoneId;
use mtg_ir::Ability;
use mtg_ir::continuous::ContinuousModification;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{ObjRef, PlayerRef, Value};
use mtg_ir::trigger::{PlayerFilter, StepPattern, Trigger, TriggeredAbility};

fn draw_when_it_dies() -> TriggeredAbility {
    super::dies(vec![Effect::Draw {
        count: Value::Fixed(Qty::ONE),
        player: PlayerRef::You,
    }])
}

fn sacrifice() -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Phase {
            step: StepPattern::BeginningOfEndStep,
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

pub(super) fn text_of(trigger: &TriggeredAbility) -> Option<&'static str> {
    if *trigger == draw_when_it_dies() {
        Some("Blitz: when this creature dies, draw a card.")
    } else if *trigger == sacrifice() {
        Some("Blitz: sacrifice this creature.")
    } else {
        None
    }
}

pub(crate) fn abilities_of_blitzed(permanent: &ObjectState) -> Vec<ContinuousModification> {
    if permanent.cast_for != Some(KeywordId::Blitz) || permanent.face_down {
        return Vec::new();
    }
    vec![
        ContinuousModification::AddKeyword(KeywordId::Haste),
        ContinuousModification::AddAbility(Box::new(Ability::Triggered(draw_when_it_dies()))),
    ]
}

impl Game {
    pub(crate) fn sacrifice_blitzed_at_the_end_step(
        &mut self,
        permanent: GroupId,
        controller: usize,
    ) {
        let blitzed = self
            .battlefield
            .find(permanent)
            .is_some_and(|group| group.state.cast_for == Some(KeywordId::Blitz));
        if !blitzed {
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
            ability: sacrifice(),
            one_shot: true,
            until_end_of_turn: false,
            x_value: None,
            granter: None,
        });
    }

    pub(crate) fn blitz_from_graveyard(&self, card: &Group) -> Vec<KeywordCast> {
        if !self.may_cast_from_graveyard_for(card, KeywordId::Blitz) {
            return Vec::new();
        }
        self.keyword_casts(
            card,
            ZoneId::Graveyard(card.state.owner.0),
            KeywordId::Blitz,
        )
    }
}
