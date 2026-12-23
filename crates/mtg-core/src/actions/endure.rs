use crate::catalog::TokenDef;
use crate::decision::DecisionRequest;
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::replacement::PendingEvent;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use crate::zone::ZoneId;
use mtg_ir::effect::Effect;
use mtg_ir::mana::Color;
use mtg_ir::obj_ref::CounterKind;

impl Game {
    pub(crate) fn action_endure(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let Effect::Endure { target, count } = eff else {
            return;
        };
        let n = self
            .eval_context_value(count, context)
            .to_usize()
            .unwrap_or(0) as u32;
        if n == 0 {
            return;
        }
        let affected = self.get_affected_groups(target, controller, context);
        let Some(gid) = affected
            .first()
            .and_then(|(gid, _, _)| self.split_and_pin_one(ZoneId::Battlefield, *gid))
        else {
            let seat = self
                .referred_object(target, context)
                .and_then(|gid| self.lki.get(gid))
                .map(|last| last.state.controller.0);
            if let Some(seat) = seat {
                self.create_endure_spirit(seat, n);
            }
            return;
        };
        let Some(seat) = self
            .battlefield
            .find(gid)
            .map(|g| self.effective_controller(g))
        else {
            return;
        };
        let name = self.group_name(gid);
        let asker = self.stack_group_asker(context.source);
        context.pending = Some(PendingResolutionChoice::Endure {
            object: gid,
            seat,
            count: n,
        });
        self.pending_request = Some(DecisionRequest::ChooseEffectOption {
            seat,
            title: format!("Endure {n}"),
            options: vec![
                format!("Put {n} +1/+1 counters on {name}"),
                format!("Create a {n}/{n} white Spirit creature token"),
            ],
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
        });
    }

    pub(crate) fn finish_endure(
        &mut self,
        choice: usize,
        object: GroupId,
        seat: usize,
        count: u32,
    ) {
        if choice == 0 {
            let scaled =
                Qty::from(i64::from(count) * self.counters_put_factor(seat, CounterKind::P1P1));
            self.apply_and_execute_event(PendingEvent::PutCounters {
                object,
                controller: seat,
                counter: CounterKind::P1P1,
                count: scaled,
                qty: Qty::ONE,
            });
        } else {
            self.create_endure_spirit(seat, count);
        }
    }

    fn create_endure_spirit(&mut self, seat: usize, count: u32) {
        let size = i32::try_from(count).unwrap_or(i32::MAX);
        let spirit = TokenDef::creature(&["Spirit"], Color::White, size, size);
        self.create_tokens_for(seat, spirit, Qty::ONE);
    }
}
