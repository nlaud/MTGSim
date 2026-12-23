use crate::decision::{DecisionRequest, PermanentPickPurpose};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::queued_choices::QueuedChoice;
use crate::replacement::PendingEvent;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use mtg_ir::effect::Effect;
use mtg_ir::obj_ref::CounterKind;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conniver {
    pub object: GroupId,
    pub seat: usize,
    pub count: usize,
}

impl Game {
    pub(crate) fn action_connive(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Connive { target, count } = eff else {
            return;
        };
        let n = self
            .eval_context_value(count, context)
            .to_usize()
            .unwrap_or(0);
        let mut connivers = Vec::new();
        for (gid, qty, _) in self.get_affected_groups(target, controller, context) {
            let Some(seat) = self
                .battlefield
                .find(gid)
                .map(|g| self.effective_controller(g))
            else {
                continue;
            };
            for _ in 0..qty.to_usize().unwrap_or(1) {
                let object = self
                    .split_and_pin_one(crate::zone::ZoneId::Battlefield, gid)
                    .unwrap_or(gid);
                connivers.push(Conniver {
                    object,
                    seat,
                    count: n,
                });
            }
        }
        if connivers.is_empty()
            && let Some(object) = self.referred_object(target, context)
            && let Some(seat) = self.lki.get(object).map(|s| s.state.controller.0)
        {
            connivers.push(Conniver {
                object,
                seat,
                count: n,
            });
        }
        self.connive_next(connivers, context);
    }

    pub(crate) fn connive_next(
        &mut self,
        connivers: Vec<Conniver>,
        context: &mut ResolutionContext,
    ) {
        let seats = self.apnap_order(connivers.iter().map(|c| c.seat).collect());
        let Some(&seat) = seats.first() else {
            return;
        };
        let mut choices: Vec<&crate::object::Group> = Vec::new();
        for conniver in connivers.iter().filter(|c| c.seat == seat) {
            if let Some(group) = self.battlefield.find(conniver.object)
                && !choices.iter().any(|other| other.state == group.state)
            {
                choices.push(group);
            }
        }
        let options: Vec<GroupId> = choices.iter().map(|g| g.id).collect();
        match options.as_slice() {
            [_, _, ..] => {
                let asker = self.stack_group_asker(context.source);
                context.pending = Some(PendingResolutionChoice::Connive { connivers });
                self.pending_request = Some(DecisionRequest::ChoosePermanent {
                    seat,
                    purpose: PermanentPickPurpose::Connive,
                    options,
                    cancellable: false,
                    source_name: asker.source_name,
                    text: asker.text,
                });
            }
            _ => {
                if let Some(first) = connivers.iter().find(|c| c.seat == seat) {
                    let object = first.object;
                    self.connive_with(object, connivers, context);
                }
            }
        }
    }

    pub(crate) fn connive_with(
        &mut self,
        object: GroupId,
        mut connivers: Vec<Conniver>,
        context: &mut ResolutionContext,
    ) {
        let Some(place) = connivers.iter().position(|c| c.object == object) else {
            return;
        };
        let conniver = connivers.remove(place);
        let seat = conniver.seat;
        let count = conniver.count;
        if count == 0 {
            self.connive_next(connivers, context);
            return;
        }
        context.last_nonland_discarded = 0;
        self.draw_cards(seat, count);
        context.queued_choices.insert(
            0,
            QueuedChoice::ConniveAfterDiscard {
                object,
                seat,
                remaining: connivers,
            },
        );
        context
            .queued_choices
            .insert(0, QueuedChoice::Discard { seat, count });
        self.run_queued_choices(context);
    }

    pub(crate) fn finish_connive(
        &mut self,
        object: GroupId,
        seat: usize,
        remaining: Vec<Conniver>,
        context: &mut ResolutionContext,
    ) {
        let nonlands = context.last_nonland_discarded;
        context.last_nonland_discarded = 0;
        if nonlands > 0
            && let Some(holder) = self
                .battlefield
                .find(object)
                .map(|g| self.effective_controller(g))
        {
            let count =
                Qty::from(i64::from(nonlands) * self.counters_put_factor(seat, CounterKind::P1P1));
            self.apply_and_execute_event(PendingEvent::PutCounters {
                object,
                controller: holder,
                counter: CounterKind::P1P1,
                count,
                qty: Qty::ONE,
            });
        }
        self.game_events.push(GameEvent {
            kind: GameEventKind::Connive {
                object,
                player: seat,
            },
            qty: Qty::ONE,
        });
        self.connive_next(remaining, context);
    }
}
