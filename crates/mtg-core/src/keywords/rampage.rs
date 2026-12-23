use crate::game::Game;
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{ObjRef, Value};
use mtg_ir::trigger::{EventPattern, Trigger, TriggeredAbility};

pub(super) fn trigger(bonus: Value) -> TriggeredAbility {
    let bonus = Value::Product(
        Box::new(bonus),
        Box::new(Value::CreaturesBlocking {
            of: ObjRef::Source,
            beyond: 1,
        }),
    );
    TriggeredAbility {
        trigger: Trigger::Event {
            event: EventPattern::BecomesBlocked {
                attacker: Filter::SelfRef,
                blocker: None,
                count: None,
            },
            one_or_more: false,
        },
        effects: vec![Effect::PumpByValue {
            affected: Affected::Ref(ObjRef::Source),
            power: bonus.clone(),
            toughness: bonus,
        }],
        optional: false,
        intervening_if: None,
        limit: None,
        functions_in: None,
    }
}

impl Game {
    pub(crate) fn creatures_blocking(
        &self,
        of: &ObjRef,
        beyond: u32,
        context: &ResolutionContext,
    ) -> Qty {
        let attacker = match of {
            ObjRef::Triggering => context
                .trigger_context
                .as_ref()
                .and_then(|t| t.triggering_object.as_ref())
                .map(|o| o.old_group_id),
            ObjRef::Target(i) => match context.target_at(*i) {
                Some(crate::object::TargetChoice::Object(id)) => Some(*id),
                _ => None,
            },
            _ => Some(context.source_permanent()),
        };
        let Some(attacker) = attacker.and_then(|id| self.battlefield.find(id)) else {
            return Qty::ZERO;
        };
        let blockers = self
            .blocks
            .iter()
            .filter(|b| b.attacker_group == attacker.id)
            .fold(Qty::ZERO, |sum, b| &sum + &b.qty);
        let each = if attacker.state.band.is_some() {
            blockers
        } else {
            blockers.div_whole(&attacker.qty).unwrap_or(blockers)
        };
        (&each - &Qty::from(i64::from(beyond))).max(Qty::ZERO)
    }
}
