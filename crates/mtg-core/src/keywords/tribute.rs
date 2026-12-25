use super::enter_asks::Asked;
use crate::decision::{Decision, DecisionRequest};
use crate::game::Game;
use crate::object::GroupId;
use crate::replacement::{EnterAsk, PendingEvent};
use mtg_ir::ChosenValue;
use mtg_ir::ability::StaticAbility;
use mtg_ir::obj_ref::{CounterKind, Value};
use mtg_ir::replacement::ReplacementKind;

pub(super) fn enters_with(count: Value) -> StaticAbility {
    super::as_enters(ReplacementKind::Tribute { count }, None)
}

impl Game {
    pub(super) fn ask_tribute(
        &mut self,
        object: GroupId,
        controller: usize,
        count: &Value,
        chosen: Option<usize>,
    ) -> Asked {
        let opponents: Vec<usize> = (0..self.players.len())
            .filter(|&seat| seat != controller && !self.players[seat].lost)
            .collect();
        let only = match opponents[..] {
            [] => return Asked::Nothing,
            [only] => Some(only),
            _ => None,
        };
        let source_name = self.entering_asker(object).source_name;
        let tribute = self.eval_enters_count(count, object);
        self.pending_request = Some(match chosen.or(only) {
            Some(seat) => DecisionRequest::ChooseOptional {
                seat,
                ability: object,
                source_name,
                text: format!("Tribute: put {tribute} +1/+1 counters on it?"),
                skips_step: false,
            },
            None => DecisionRequest::ChoosePlayer {
                seat: controller,
                options: opponents,
                source_name,
                text: format!("Tribute {tribute}"),
                cancellable: false,
                assists: false,
                gift: None,
            },
        });
        Asked::Candidates(Vec::new())
    }

    fn asked_tribute(&mut self) -> Option<&mut Option<usize>> {
        match &mut self.pending_enter_copy.as_mut()?.event {
            PendingEvent::EntersBattlefield { asks, .. } => match asks.first_mut()? {
                EnterAsk::Tribute { opponent, .. } => Some(opponent),
                _ => None,
            },
            _ => None,
        }
    }

    pub(crate) fn choose_tribute_opponent(&mut self, seat: usize) -> bool {
        let Some(opponent) = self.asked_tribute() else {
            return false;
        };
        *opponent = Some(seat);
        self.decision_log
            .push(Decision::ChoosePlayer { choice: seat });
        self.pending_request = None;
        if let Some(pending) = self.pending_enter_copy.take() {
            self.resume_enter(pending.event);
        }
        true
    }

    pub(crate) fn answer_tribute(&mut self, accept: bool) -> bool {
        if self.asked_tribute().is_none() {
            return false;
        }
        let Ok((mut event, EnterAsk::Tribute { count, .. })) = self.take_enter_ask() else {
            return false;
        };
        self.decision_log.push(Decision::ChooseOptional { accept });
        let mut paid = false;
        if let PendingEvent::EntersBattlefield { object, .. } = event
            && let Some(group) = self.battlefield.find(object)
        {
            paid = accept && !self.counters_blocked(&group.state, CounterKind::P1P1);
        }
        if accept {
            self.add_enter_counters(&mut event, CounterKind::P1P1, count);
        }
        if let PendingEvent::EntersBattlefield { chosen, .. } = &mut event {
            *chosen = Some(ChosenValue::Paid { paid });
        }
        self.resume_enter(event);
        true
    }
}
