use crate::decision::{DecisionRequest, PermanentPickPurpose};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::queued_choices::QueuedChoice;
use crate::replacement::PendingEvent;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult, StepResultItem};
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::card_type::CardType;
use mtg_ir::effect::Effect;
use mtg_ir::keyword_action::KeywordAction;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    pub(crate) fn action_blight(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        step_res: &mut StepResult,
    ) {
        let Effect::Blight { player, count } = eff else {
            return;
        };
        let count = self
            .eval_context_value(count, context)
            .to_usize()
            .unwrap_or(0) as u32;
        step_res.action = Some(KeywordAction::Blight);
        let seats = self.eval_context_player(player, controller, context);
        for seat in self.apnap_order(seats) {
            context
                .queued_choices
                .push(QueuedChoice::Blight { seat, count });
        }
    }

    pub(crate) fn blight_options(&self, seat: usize, count: u32) -> Vec<GroupId> {
        self.battlefield
            .groups
            .iter()
            .filter(|g| {
                self.effective_controller(g) == seat
                    && self.with_characteristics(g, |c| c.card_types.contains(&CardType::Creature))
                    && (count == 0 || !self.counters_blocked(&g.state, CounterKind::M1M1))
            })
            .map(|g| g.id)
            .collect()
    }

    pub(crate) fn blight_player(
        &mut self,
        seat: usize,
        count: u32,
        context: &mut ResolutionContext,
    ) {
        let options = self.blight_options(seat, count);
        match options.as_slice() {
            [] => self.keyword_action_done(KeywordAction::Blight, seat, None),
            [only] => self.finish_blight(*only, seat, count, context),
            _ => {
                let asker = self.stack_group_asker(context.source);
                context.pending = Some(PendingResolutionChoice::Blight { seat, count });
                self.pending_request = Some(DecisionRequest::ChoosePermanent {
                    seat,
                    purpose: PermanentPickPurpose::Blight { count },
                    options,
                    cancellable: false,
                    source_name: asker.source_name,
                    text: asker.text,
                });
            }
        }
    }

    pub(crate) fn finish_blight(
        &mut self,
        creature: GroupId,
        seat: usize,
        count: u32,
        context: &mut ResolutionContext,
    ) {
        let blighted = self.blight_creature(creature, seat, count);
        if let Some(step) = context.steps.last_mut() {
            step.objects.extend(blighted);
        }
    }

    pub(crate) fn blight_creature(
        &mut self,
        creature: GroupId,
        seat: usize,
        count: u32,
    ) -> Option<StepResultItem> {
        let one = self.split_and_pin_one(ZoneId::Battlefield, creature)?;
        if count > 0 {
            let scaled =
                Qty::from(i64::from(count) * self.counters_put_factor(seat, CounterKind::M1M1));
            self.apply_and_execute_event(PendingEvent::PutCounters {
                object: one,
                controller: seat,
                counter: CounterKind::M1M1,
                count: scaled,
                qty: Qty::ONE,
            });
        }
        self.keyword_action_done(KeywordAction::Blight, seat, Some(one));
        self.battlefield.find(one).map(|g| StepResultItem {
            group_id: one,
            qty: Qty::ONE,
            snapshot: ObjectSnapshot {
                old_group_id: one,
                state: g.state.clone(),
                zone: ZoneId::Battlefield,
                types: None,
            },
        })
    }
}
