use crate::game::Game;
use crate::resolution::ResolutionContext;
use mtg_ir::effect::Effect;
use mtg_ir::filter::Filter;
use mtg_ir::keyword_action::KeywordAction;
use mtg_ir::obj_ref::Value;
use mtg_ir::trigger::{EventPattern, TriggeredAbility};

pub(super) fn trigger(count: Value) -> TriggeredAbility {
    super::event_trigger(
        EventPattern::Attacks {
            filter: Filter::SelfRef,
            alone: false,
        },
        vec![Effect::Firebend { count }],
    )
}

impl Game {
    pub(crate) fn firebend(
        &mut self,
        count: &Value,
        controller: usize,
        context: &ResolutionContext,
    ) {
        let each = self.eval_context_value(count, context);
        if each.is_positive() {
            let red = &each * &context.batch_qty;
            let lasts = self.combat_in_progress();
            let pool = &mut self.players[controller].mana_pool;
            if lasts {
                pool.add_lasting_red(&red);
            } else {
                pool.add(mtg_ir::mana::ManaColor::Red, &red);
            }
        }
        self.keyword_action_done(KeywordAction::Firebend, controller, None);
    }

    pub(crate) fn end_lasting_mana(&mut self) {
        for player in &mut self.players {
            let pool = &mut player.mana_pool;
            if pool.lasting_red.is_positive() {
                let lost = std::mem::take(&mut pool.lasting_red);
                pool.red = (&pool.red - &lost).max(crate::qty::Qty::ZERO);
            }
        }
    }
}
