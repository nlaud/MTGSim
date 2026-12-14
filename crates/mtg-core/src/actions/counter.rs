use crate::decision::DecisionRequest;
use crate::game::Game;
use crate::object::{GroupId, ObjectKind, TargetChoice};
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use mtg_ir::effect::Effect;

impl Game {
    pub(crate) fn action_counter_unless_pays(
        &mut self,
        eff: &Effect,
        _controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::CounterUnlessPays { cost } = eff else {
            return;
        };
        if let Some(TargetChoice::Object(spell)) = context.targets.first().copied()
            && let Some(run) = self.stack.find(spell)
        {
            let payer = run.state.controller.0;
            if self.can_pay_ward_cost(payer, cost) {
                let asker = self.stack_group_asker(context.source);
                self.pending_request = Some(DecisionRequest::PayWard {
                    seat: payer,
                    spell,
                    ward_source: context.source,
                    cost: cost.clone(),
                    source_name: asker.source_name,
                    text: asker.text,
                });
            } else {
                self.counter_stack_object(spell, &Qty::ONE);
            }
        }
    }

    pub(crate) fn action_counter_all_spells(
        &mut self,
        eff: &Effect,
        _controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::CounterAllSpells { except_source } = eff else {
            return;
        };
        let source = context.source_permanent();
        let spells: Vec<(GroupId, Qty)> = self
            .stack
            .iter_top_to_bottom()
            .filter(|r| matches!(r.state.kind, ObjectKind::Card(_)))
            .filter(|r| !(*except_source && r.id == source))
            .map(|r| (r.id, r.qty.clone()))
            .collect();
        for (gid, qty) in spells {
            self.counter_stack_object(gid, &qty);
        }
    }

    pub(crate) fn action_counter_spell(
        &mut self,
        eff: &Effect,
        _controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::CounterSpell { target: _ } = eff else {
            return;
        };
        if let Some(TargetChoice::Object(gid)) = context.current_targets.first().copied() {
            self.counter_stack_object(gid, &Qty::ONE);
        }
    }
}
