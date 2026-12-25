use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{DecisionOutcome, Game};
use crate::object::{GroupId, PlayerId};
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    pub(crate) fn time_travel_options(&self, seat: usize) -> Vec<(GroupId, bool)> {
        let mut out = Vec::new();
        for g in &self.battlefield.groups {
            if self.effective_controller(g) == seat
                && g.state
                    .counters
                    .get(&CounterKind::Time)
                    .is_some_and(Qty::is_positive)
            {
                out.push((g.id, false));
            }
        }
        for g in &self.exile.groups {
            if g.state.owner == PlayerId(seat) && self.is_suspended(g) {
                out.push((g.id, true));
            }
        }
        out
    }

    pub(crate) fn action_time_travel(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::TimeTravel { player } = eff else {
            return;
        };
        let seats = self.eval_context_player(player, controller, context);
        let Some(&seat) = seats.first() else {
            return;
        };
        let options = self.time_travel_options(seat);
        if options.is_empty() {
            return;
        }
        let asker = self.stack_group_asker(context.source);
        self.pending_request = Some(DecisionRequest::ChooseTimeTravel {
            seat,
            options,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    pub(crate) fn apply_choose_time_travel(
        &mut self,
        choices: Vec<(GroupId, bool)>,
    ) -> Result<DecisionOutcome, DecisionError> {
        let Some(DecisionRequest::ChooseTimeTravel { seat, options, .. }) =
            self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision("Not time traveling".into()));
        };
        for (gid, _) in &choices {
            let wanted = choices.iter().filter(|(other, _)| other == gid).count();
            if !options.iter().any(|(option, _)| option == gid)
                || wanted > self.time_travel_copies(*gid)
            {
                return Err(DecisionError::InvalidDecision(
                    "That object cannot be chosen, or was chosen too often".into(),
                ));
            }
        }
        self.pending_request = None;
        self.decision_log.push(Decision::ChooseTimeTravel {
            choices: choices.clone(),
        });
        for (gid, add) in choices {
            let in_exile = options.iter().any(|(o, ex)| *o == gid && *ex);
            let zone = if in_exile {
                ZoneId::Exile
            } else {
                ZoneId::Battlefield
            };
            let Some(one) = self.split_and_pin_one(zone, gid) else {
                continue;
            };
            if in_exile {
                if add {
                    self.put_counters_on_exiled(one, &Qty::ONE, CounterKind::Time, &Qty::ONE);
                } else {
                    self.remove_counters_from(one, &Qty::ONE, CounterKind::Time, &Qty::ONE);
                }
            } else if add {
                let count = Qty::from(self.counters_put_factor(seat, CounterKind::Time));
                self.apply_and_execute_event(PendingEvent::PutCounters {
                    object: one,
                    controller: seat,
                    counter: CounterKind::Time,
                    count,
                    qty: Qty::ONE,
                });
            } else {
                self.remove_counters_from(one, &Qty::ONE, CounterKind::Time, &Qty::ONE);
            }
        }
        if self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
        }
        Ok(DecisionOutcome::Handled)
    }

    fn time_travel_copies(&self, gid: GroupId) -> usize {
        self.battlefield
            .find(gid)
            .or_else(|| self.exile.find(gid))
            .map_or(0, |g| g.qty.to_usize().unwrap_or(usize::MAX))
    }
}
