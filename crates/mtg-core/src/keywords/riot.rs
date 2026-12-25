use super::enter_asks::Asked;
use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::{DecisionOutcome, Game};
use crate::object::GroupId;
use crate::qty::Qty;
use crate::replacement::{EnterAsk, PendingEvent};
use mtg_ir::continuous::{ContinuousModification, EffectDuration};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::{CounterKind, Value};

const WITH_COUNTER: usize = 0;

impl Game {
    pub(crate) fn add_riot_questions(&self, event: &mut PendingEvent) {
        let PendingEvent::EntersBattlefield { object, asks, .. } = event else {
            return;
        };
        let times = self.battlefield.find(*object).map_or(0, |group| {
            self.with_characteristics(group, |c| {
                super::keyword_abilities(&c.abilities, KeywordId::Riot).count()
            })
        });
        asks.extend((0..times).map(|_| EnterAsk::Riot));
    }

    pub(super) fn ask_riot(&mut self, object: GroupId, seat: usize) -> Asked {
        let asker = self.entering_asker(object);
        self.pending_request = Some(DecisionRequest::ChooseEffectOption {
            seat,
            title: "Riot".to_string(),
            options: vec![
                "Enter with a +1/+1 counter".to_string(),
                "Enter with haste".to_string(),
            ],
            cancellable: false,
            source_name: asker.source_name,
            text: asker.text,
        });
        Asked::Candidates(vec![object])
    }

    pub(super) fn finish_riot(
        &mut self,
        choice: usize,
        mut event: PendingEvent,
    ) -> Result<DecisionOutcome, DecisionError> {
        self.decision_log
            .push(Decision::ChooseEffectOption { choice });
        if choice == WITH_COUNTER {
            self.add_enter_counters(&mut event, CounterKind::P1P1, Value::Fixed(Qty::ONE));
        } else if let PendingEvent::EntersBattlefield {
            object, controller, ..
        } = event
        {
            self.apply_effect_to_objects(
                &[object],
                ContinuousModification::AddKeyword(KeywordId::Haste),
                EffectDuration::Indefinite,
                object,
                controller,
            );
        }
        self.resume_enter(event);
        Ok(DecisionOutcome::Handled)
    }
}
