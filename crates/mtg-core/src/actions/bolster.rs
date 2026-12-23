use crate::decision::{DecisionRequest, PermanentPickPurpose};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    pub(crate) fn action_bolster(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Bolster { count } = eff else {
            return;
        };
        let amount = self.eval_context_value(count, context);
        if amount <= Qty::ZERO {
            return;
        }
        let mut min_tough: Option<i32> = None;
        let mut candidates: Vec<(GroupId, i32)> = Vec::new();
        for g in &self.battlefield.groups {
            if self.effective_controller(g) != controller {
                continue;
            }
            let (is_creature, toughness) = self.with_characteristics(g, |c| {
                (
                    c.card_types.contains(&CardType::Creature),
                    c.toughness.unwrap_or(0),
                )
            });
            if !is_creature {
                continue;
            }
            min_tough = Some(match min_tough {
                Some(m) => m.min(toughness),
                None => toughness,
            });
            candidates.push((g.id, toughness));
        }
        let Some(min_t) = min_tough else {
            return;
        };
        let options: Vec<GroupId> = candidates
            .into_iter()
            .filter(|(_, t)| *t == min_t)
            .map(|(id, _)| id)
            .collect();
        match options.as_slice() {
            [] => {}
            [only] => self.apply_bolster_to(*only, &amount),
            _ => {
                let asker = self.stack_group_asker(context.source);
                context.pending = Some(PendingResolutionChoice::Bolster {
                    count: amount.clone(),
                });
                self.pending_request = Some(DecisionRequest::ChoosePermanent {
                    seat: controller,
                    purpose: PermanentPickPurpose::Bolster {
                        count: amount.to_usize().unwrap_or(0) as u32,
                    },
                    options,
                    cancellable: false,
                    source_name: asker.source_name,
                    text: asker.text,
                });
            }
        }
    }

    pub(crate) fn apply_bolster_to(&mut self, gid: GroupId, amount: &Qty) {
        let Some(holder) = self
            .battlefield
            .find(gid)
            .map(|g| self.effective_controller(g))
        else {
            return;
        };
        let count = amount * &Qty::from(self.counters_put_factor(holder, CounterKind::P1P1));
        self.apply_and_execute_event(PendingEvent::PutCounters {
            object: gid,
            controller: holder,
            counter: CounterKind::P1P1,
            count,
            qty: Qty::ONE,
        });
    }
}
