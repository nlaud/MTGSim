use crate::game::Game;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::ResolutionContext;
use crate::triggers::DelayedTrigger;
use crate::zone::ZoneId;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::ObjRef;
use mtg_ir::trigger::{PlayerFilter, StepPattern, Trigger, TriggeredAbility};

pub(super) fn exile_at_the_end_step() -> TriggeredAbility {
    TriggeredAbility {
        trigger: Trigger::Phase {
            step: StepPattern::BeginningOfEndStep,
            whose: PlayerFilter::Any,
        },
        effects: vec![Effect::Exile {
            target: Affected::Ref(ObjRef::Source),
            until: None,
        }],
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in: None,
    }
}

pub(super) fn exiles(trigger: &TriggeredAbility) -> bool {
    *trigger == exile_at_the_end_step()
}

impl Game {
    pub(crate) fn unearth(&mut self, controller: usize, context: &ResolutionContext) {
        let card = context.source_permanent();
        let Some((from, state)) = self.card_to_return(card, false) else {
            return;
        };
        if !self.card_can_enter_battlefield(&state, false) {
            return;
        }
        self.lki.record(card, state, from);
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: Some(controller),
            object: card,
            from,
            to: ZoneId::Battlefield,
            qty: Qty::ONE,
        });
        let Some((ZoneId::Battlefield, unearthed)) = self.lki.moved_to(card) else {
            return;
        };
        self.modify_battlefield_state(unearthed, &Qty::ONE, |state| state.unearthed = true);
        self.apply_effect_to_objects(
            &[unearthed],
            ContinuousModification::AddKeyword(KeywordId::Haste),
            EffectDuration::Indefinite,
            context.source,
            controller,
        );
        let id = self.gen_group_id().0;
        self.delayed_triggers.push(DelayedTrigger {
            object: self
                .snapshot_object(unearthed, ZoneId::Battlefield)
                .map(Box::new),
            id,
            source: unearthed,
            controller,
            ability: exile_at_the_end_step(),
            one_shot: true,
            until_end_of_turn: false,
            x_value: None,
            granter: None,
        });
    }

    pub(crate) fn exile_unearthed_instead(&self, event: &mut PendingEvent) {
        if let PendingEvent::ZoneChange {
            object,
            from: ZoneId::Battlefield,
            to,
            ..
        } = event
            && self
                .battlefield
                .find(*object)
                .is_some_and(|group| group.state.unearthed)
        {
            *to = ZoneId::Exile;
        }
    }
}
