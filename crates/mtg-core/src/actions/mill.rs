use crate::decision::DecisionError;
use crate::game::Game;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn can_mill(&self, seat: usize, count: u32) -> bool {
        self.players[seat]
            .library
            .total_count()
            .to_usize()
            .is_none_or(|cards| cards >= count as usize)
    }

    pub(crate) fn pay_mill_cost(&mut self, seat: usize, count: u32) -> Result<(), DecisionError> {
        if !self.can_mill(seat, count) {
            return Err(DecisionError::InvalidDecision(
                "Not enough cards in library to mill".into(),
            ));
        }
        self.mill_cards(seat, count as usize);
        Ok(())
    }

    pub(crate) fn action_mill(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let Effect::Mill { count, player } = eff else {
            return;
        };
        step_res.action = Some(mtg_ir::KeywordAction::Mill);
        let total = &self.eval_context_value(count, context) * &context.batch_qty;
        let cards = total.to_usize().unwrap_or(usize::MAX);
        for p in self.eval_context_player(player, controller, context) {
            for old_id in self.mill_cards(p, cards) {
                if let Some((zone, landed)) = self.lki.moved_to(old_id)
                    && let Some(state) = match zone {
                        crate::zone::ZoneId::Graveyard(s) => self.players[s].graveyard.find(landed),
                        crate::zone::ZoneId::Exile => self.exile.find(landed),
                        _ => None,
                    }
                    .map(|g| g.state.clone())
                {
                    step_res.objects.push(crate::resolution::StepResultItem {
                        group_id: landed,
                        qty: crate::qty::Qty::ONE,
                        snapshot: crate::zone::ObjectSnapshot {
                            old_group_id: old_id,
                            state,
                            zone,
                            types: None,
                        },
                    });
                }
            }
        }
    }
}
