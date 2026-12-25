use crate::game::Game;
use crate::object::AbilityOnStack;
use crate::qty::Qty;
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::{CounterKind, ObjRef, Value};
use mtg_ir::trigger::TriggeredAbility;

impl Game {
    pub(crate) fn keyword_question(
        &self,
        ability: &TriggeredAbility,
        on_stack: &AbilityOnStack,
    ) -> Option<String> {
        match ability.effects.as_slice() {
            [
                Effect::MoveCounters {
                    from: Affected::Ref(ObjRef::Source),
                    to: Affected::Ref(ObjRef::Triggering),
                    counter: CounterKind::P1P1,
                    count: Value::Fixed(count),
                },
            ] if *count == Qty::ONE => {
                let entered = on_stack
                    .trigger_context
                    .as_ref()?
                    .triggering_object
                    .as_ref()?;
                let name = self.public_object_name(&entered.state);
                Some(format!("Move a +1/+1 counter to {name}?"))
            }
            [
                Effect::Ripple {
                    count: Value::Fixed(count),
                },
            ] => Some(format!("Reveal the top {count} cards of your library?")),
            _ => None,
        }
    }
}
