use crate::decision::DecisionRequest;
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::{PendingResolutionChoice, ResolutionContext};
use crate::zone::ZoneId;
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::obj_ref::{CounterKind, PlayerRef, Value};
use mtg_ir::trigger::{EventPattern, TriggeredAbility};
use mtg_ir::zone::ZoneKind;

const WITH_COUNTERS: usize = 0;

pub(super) fn trigger(count: Value) -> TriggeredAbility {
    super::event_trigger(
        EventPattern::ZoneChange {
            filter: Filter::SelfRef,
            from: None,
            to: Some(ZoneKind::Battlefield),
        },
        vec![Effect::Fabricate { count }],
    )
}

fn servos(count: Qty) -> Effect {
    Effect::CreateToken {
        count: Value::Fixed(count),
        power: 1,
        toughness: 1,
        colors: Vec::new(),
        subtypes: vec!["Servo".to_string()],
        card_types: vec![CardType::Artifact, CardType::Creature],
        keywords: Vec::new(),
        abilities: Vec::new(),
        player: PlayerRef::You,
        name: None,
        supertypes: Vec::new(),
    }
}

impl Game {
    pub(crate) fn fabricate(
        &mut self,
        count: &Value,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        let count = self.eval_context_value(count, context);
        if !count.is_positive() {
            return;
        }
        let Some(object) = self.split_and_pin_one(ZoneId::Battlefield, context.source_permanent())
        else {
            self.run_effects(&[servos(count)], controller, context);
            return;
        };
        let name = self.group_name(object);
        let asker = self.stack_group_asker(context.source);
        let several = if count == Qty::ONE { "" } else { "s" };
        self.pending_request = Some(DecisionRequest::ChooseEffectOption {
            seat: controller,
            title: format!("Fabricate {count}"),
            options: vec![
                format!("Put {count} +1/+1 counter{several} on {name}"),
                format!("Create {count} 1/1 Servo token{several}"),
            ],
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
        });
        context.pending = Some(PendingResolutionChoice::Fabricate { object, count });
    }

    pub(crate) fn finish_fabricate(
        &mut self,
        choice: usize,
        object: GroupId,
        count: Qty,
        controller: usize,
        context: &mut ResolutionContext,
    ) {
        if choice == WITH_COUNTERS {
            self.put_counters_by(controller, object, CounterKind::P1P1, &count);
        } else {
            self.run_effects(&[servos(count)], controller, context);
        }
    }
}
