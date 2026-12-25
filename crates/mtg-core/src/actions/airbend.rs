use crate::game::Game;
use crate::replacement::PendingEvent;
use crate::resolution::{ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::effect::Effect;
use mtg_ir::keyword_action::KeywordAction;
use mtg_ir::mana::ManaCost;

impl Game {
    pub(crate) fn action_airbend(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let Effect::Airbend { target } = eff else {
            return;
        };
        let affected = self.get_affected_groups(target, controller, context);
        let mut exiled_any = false;
        step_res.action = Some(KeywordAction::Airbend);
        let alt_cost = ManaCost {
            generic: 2,
            ..Default::default()
        };
        for (gid, qty, state) in affected {
            let Some(from) = self.zone_of(gid) else {
                continue;
            };
            if from == ZoneId::Battlefield {
                self.record_battlefield_lki(gid, state.clone());
            }
            let owner = state.owner.0;
            step_res.objects.push(crate::resolution::StepResultItem {
                group_id: gid,
                qty: qty.clone(),
                snapshot: crate::zone::ObjectSnapshot {
                    old_group_id: gid,
                    state: state.clone(),
                    zone: from,
                    types: self.types_in_play(gid),
                },
            });
            self.apply_and_execute_event(PendingEvent::ZoneChange {
                under: None,
                object: gid,
                from,
                to: ZoneId::Exile,
                qty: qty.clone(),
            });
            let Some((ZoneId::Exile, landed)) = self.lki.moved_to(gid) else {
                continue;
            };
            exiled_any = true;
            self.modify_exiled(landed, &qty, |state| {
                state.may_cast_by = Some(owner);
                state.may_cast_alt_cost = Some(alt_cost.clone());
            });
        }
        if exiled_any {
            self.keyword_action_done(KeywordAction::Airbend, controller, None);
        }
    }
}
