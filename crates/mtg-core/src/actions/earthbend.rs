use crate::game::Game;
use crate::object::{GroupId, TargetChoice};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::card_type::CardType;
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::effect::Effect;
use mtg_ir::keyword::KeywordId;
use mtg_ir::keyword_action::KeywordAction;
use mtg_ir::obj_ref::{CounterKind, Value};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EarthbendWatch {
    pub object: GroupId,
    pub controller: usize,
}

impl Game {
    pub(crate) fn action_earthbend(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Earthbend { count, .. } = eff else {
            return;
        };
        let Some(TargetChoice::Object(raw_gid)) = context.current_targets.first().copied() else {
            return;
        };
        let Some(gid) = self.split_and_pin_one(ZoneId::Battlefield, raw_gid) else {
            return;
        };
        let Some(holder) = self
            .battlefield
            .find(gid)
            .map(|g| self.effective_controller(g))
        else {
            return;
        };
        for modification in [
            ContinuousModification::AddType(CardType::Creature),
            ContinuousModification::SetPt {
                power: Value::Fixed(Qty::ZERO),
                toughness: Value::Fixed(Qty::ZERO),
            },
            ContinuousModification::AddKeyword(KeywordId::Haste),
        ] {
            self.apply_effect_to_objects(
                &[gid],
                modification,
                EffectDuration::Indefinite,
                context.source,
                controller,
            );
        }
        let amount = self.eval_context_value(count, context);
        if amount > Qty::ZERO {
            let scaled = &amount * &Qty::from(self.counters_put_factor(holder, CounterKind::P1P1));
            self.apply_and_execute_event(PendingEvent::PutCounters {
                object: gid,
                controller: holder,
                counter: CounterKind::P1P1,
                count: scaled,
                qty: Qty::ONE,
            });
        }
        self.earthbend_watches.push(EarthbendWatch {
            object: gid,
            controller,
        });
        self.keyword_action_done(KeywordAction::Earthbend, controller, Some(gid));
    }

    pub(crate) fn action_return_earthbent(
        &mut self,
        controller: usize,
        context: &ResolutionContext,
    ) {
        let Some(snapshot) = context
            .trigger_context
            .as_ref()
            .and_then(|tc| tc.triggering_object.as_ref())
        else {
            return;
        };
        let old = snapshot.old_group_id;
        let Some((from, landed)) = self.lki.moved_to(old) else {
            return;
        };
        if !matches!(from, ZoneId::Graveyard(_) | ZoneId::Exile) {
            return;
        }
        if self.zone_of(landed) != Some(from) {
            return;
        }
        self.apply_and_execute_event(PendingEvent::ZoneChange {
            under: Some(controller),
            object: landed,
            from,
            to: ZoneId::Battlefield,
            qty: Qty::ONE,
        });
        if let Some((ZoneId::Battlefield, returned)) = self.lki.moved_to(landed)
            && let Some(group) = self.battlefield.find_mut(returned)
        {
            group.state.tapped = true;
        }
    }
}
