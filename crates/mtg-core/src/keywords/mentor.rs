use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::TargetChoice;
use crate::qty::Qty;
use crate::resolution::ResolutionContext;
use crate::zone::ZoneId;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{Cmp, CounterKind, ObjProperty, ObjRef, Value};
use mtg_ir::target::{TargetFilter, TargetSpec};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};

pub(super) fn trigger() -> TriggeredAbility {
    let weaker_attacker = Filter::And(vec![
        Filter::HasType(CardType::Creature),
        Filter::Attacking,
        Filter::PropertyCompare {
            prop: ObjProperty::Power,
            cmp: Cmp::Less,
            value: Box::new(Value::Property {
                of: ObjRef::Source,
                prop: ObjProperty::Power,
            }),
        },
    ]);
    super::event_trigger(
        EventPattern::Attacks {
            filter: Filter::SelfRef,
            alone: false,
        },
        vec![Effect::Mentor {
            target: TargetSpec::single(TargetFilter::Permanent(weaker_attacker)),
        }],
    )
}

impl Game {
    pub(crate) fn mentor(&mut self, controller: usize, context: &ResolutionContext) {
        let Some(TargetChoice::Object(target)) = context.current_targets.first().copied() else {
            return;
        };
        let Some(student) = self.split_and_pin_one(ZoneId::Battlefield, target) else {
            return;
        };
        self.put_counters_by(controller, student, CounterKind::P1P1, &Qty::ONE);
        self.game_events.push(GameEvent {
            kind: GameEventKind::Mentored {
                mentor: context.source_permanent(),
                student,
            },
            qty: Qty::ONE,
        });
    }
}
