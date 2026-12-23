use super::enter_asks::Asked;
use crate::continuous::ComputedCharacteristics;
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{DecisionOutcome, Game};
use crate::object::{GroupId, ObjectState};
use crate::qty::Qty;
use crate::replacement::{EnterAsk, PendingEvent};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{CounterKind, Value};

const WITH_COUNTER: usize = 0;

pub(crate) fn stops_blocks(chars: &ComputedCharacteristics, state: &ObjectState) -> bool {
    chars.keywords.contains(&KeywordId::Unleash)
        && state
            .counters
            .get(&CounterKind::P1P1)
            .is_some_and(Qty::is_positive)
}

impl Game {
    pub(crate) fn add_unleash_question(&self, event: &mut PendingEvent) {
        let PendingEvent::EntersBattlefield { object, asks, .. } = event else {
            return;
        };
        let has_unleash = self.battlefield.find(*object).is_some_and(|group| {
            self.with_characteristics(group, |c| c.keywords.contains(&KeywordId::Unleash))
        });
        if has_unleash {
            asks.push(EnterAsk::Unleash);
        }
    }

    pub(super) fn ask_unleash(&mut self, object: GroupId, seat: usize) -> Asked {
        let asker = self.entering_asker(object);
        self.pending_request = Some(DecisionRequest::ChooseEffectOption {
            seat,
            title: "Unleash".to_string(),
            options: vec![
                "Enter with a +1/+1 counter and be unable to block".to_string(),
                "Enter without the counter".to_string(),
            ],
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
        });
        Asked::Candidates(vec![object])
    }

    pub(super) fn finish_unleash(
        &mut self,
        choice: usize,
        mut event: PendingEvent,
    ) -> Result<DecisionOutcome, DecisionError> {
        self.decision_log
            .push(Decision::ChooseEffectOption { choice });
        if choice == WITH_COUNTER {
            self.add_enter_counters(&mut event, CounterKind::P1P1, Value::Fixed(Qty::ONE));
        }
        self.resume_enter(event);
        Ok(DecisionOutcome::Handled)
    }
}
