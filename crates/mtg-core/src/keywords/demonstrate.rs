use crate::decision::DecisionRequest;
use crate::game::Game;
use crate::resolution::{PendingResolutionChoice, ResolutionContext};
use mtg_ir::effect::{Affected, Effect};
use mtg_ir::obj_ref::{ObjRef, Value};
use mtg_ir::qty::Qty;
use mtg_ir::trigger::TriggeredAbility;

fn copy_it() -> Effect {
    Effect::CopySpellTimes {
        target: Affected::Ref(ObjRef::Source),
        count: Value::Fixed(Qty::ONE),
        choose_new_targets: true,
    }
}

pub(super) fn trigger() -> TriggeredAbility {
    TriggeredAbility {
        optional: true,
        ..super::when_cast(vec![copy_it(), Effect::Demonstrate])
    }
}

impl Game {
    pub(crate) fn demonstrate(&mut self, controller: usize, context: &mut ResolutionContext) {
        let copied = self
            .copied_spell_state(&Affected::Ref(ObjRef::Source), context)
            .is_some_and(|spell| !self.stack_object_cant_be_copied(&spell));
        if !copied {
            return;
        }
        let opponents: Vec<usize> = (0..self.players.len())
            .filter(|seat| *seat != controller && !self.players[*seat].lost)
            .collect();
        match opponents.as_slice() {
            [] => {}
            [only] => self.demonstrate_to(*only, context),
            _ => {
                let asker = self.stack_group_asker(context.source);
                context.pending = Some(PendingResolutionChoice::DemonstrateOpponent);
                self.pending_request = Some(DecisionRequest::ChoosePlayer {
                    seat: controller,
                    options: opponents,
                    assists: false,
                    gift: None,
                    cancellable: false,
                    source_name: asker.source_name,
                    text: asker.text,
                });
            }
        }
    }

    pub(crate) fn demonstrate_to(&mut self, opponent: usize, context: &mut ResolutionContext) {
        self.run_effects(&[copy_it()], opponent, context);
    }
}
