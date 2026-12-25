use crate::continuous::ComputedCharacteristics;
use crate::decision::{Decision, DecisionError, DecisionRequest, FaceOption};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use mtg_ir::ability::Ability;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::CounterKind;
use mtg_ir::replacement::CounterModification;
use mtg_ir::trigger::{EventPattern, Trigger};

const NUMERALS: [&str; 10] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];

/// A Saga whose controller chooses its chapter, and the effects that change how many lore
/// counters it enters with (rules 614.16, 702.155a).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingReadAhead {
    saga: GroupId,
    changes: Vec<CounterModification>,
}

/// The final chapter number of a Saga (rule 715.2d).
pub(crate) fn final_chapter_of(chars: &ComputedCharacteristics) -> u32 {
    chars
        .iter_abilities()
        .filter_map(|ability| match ability {
            Ability::Triggered(t) => match &t.trigger {
                Trigger::Event {
                    event: EventPattern::SagaChapter { chapter, .. },
                    ..
                } => *chapter,
                _ => None,
            },
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

impl Game {
    pub(crate) fn final_chapter(&self, saga: GroupId) -> u32 {
        self.battlefield.find(saga).map_or(0, |group| {
            self.with_characteristics(group, final_chapter_of)
        })
    }

    pub(crate) fn lore_counters_on(&self, saga: GroupId) -> i64 {
        self.battlefield
            .find(saga)
            .and_then(|g| g.state.counters.get(&CounterKind::Lore))
            .and_then(Qty::to_i64)
            .unwrap_or(0)
    }

    /// Triggers each chapter that the lore counters on a Saga reached (rule 715.2b).
    pub(crate) fn reach_chapters(&mut self, saga: GroupId, before: i64, pile: &Qty) {
        for chapter in (before + 1)..=self.lore_counters_on(saga) {
            self.game_events.push(GameEvent {
                kind: GameEventKind::SagaChapter {
                    saga,
                    chapter: Some(chapter as u32),
                },
                qty: pile.clone(),
            });
        }
    }

    pub(crate) fn ask_read_ahead(
        &mut self,
        saga: GroupId,
        changes: &[CounterModification],
    ) -> bool {
        let Some(group) = self.battlefield.find(saga) else {
            return false;
        };
        if !self
            .compute_characteristics(group)
            .keywords
            .contains(&KeywordId::ReadAhead)
        {
            return false;
        }
        let last = self.final_chapter(saga);
        if last < 2 || self.pending_request.is_some() {
            return false;
        }
        let seat = self.effective_controller(group);
        let options = (1..=last)
            .map(|n| FaceOption {
                face_index: (n - 1) as usize,
                name: NUMERALS
                    .get((n - 1) as usize)
                    .map_or_else(|| n.to_string(), |s| (*s).to_string()),
                mana_cost: None,
                is_land: false,
                is_fused: false,
                is_prototyped: false,
                keyword_cast: None,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
                unaffordable: false,
            })
            .collect();
        self.pending_read_ahead = Some(PendingReadAhead {
            saga,
            changes: changes.to_vec(),
        });
        self.pending_request = Some(DecisionRequest::ChooseFace {
            seat,
            spell_group_id: saga,
            options,
            cancellable: false,
        });
        true
    }

    pub(crate) fn apply_read_ahead_choice(
        &mut self,
        choice_index: usize,
    ) -> Result<(), DecisionError> {
        let Some(PendingReadAhead { saga, changes }) = self.pending_read_ahead.clone() else {
            return Err(DecisionError::InvalidDecision(
                "No read ahead choice is pending".to_string(),
            ));
        };
        let last = self.final_chapter(saga) as usize;
        if choice_index >= last {
            return Err(DecisionError::InvalidDecision(
                "Chapter choice out of bounds".to_string(),
            ));
        }
        self.pending_read_ahead = None;
        let Some((qty, controller)) = self
            .battlefield
            .find(saga)
            .map(|g| (g.qty.clone(), self.effective_controller(g)))
        else {
            return Ok(());
        };
        let chosen = Qty::from(choice_index as i64 + 1);
        let count = changes.iter().fold(chosen, |n, change| {
            crate::replacement::change_counter_count(&n, *change)
        });
        let count = &count * &Qty::from(self.counters_put_factor(controller, CounterKind::Lore));
        self.modify_battlefield_state(saga, &qty, |state| {
            state.counters.insert(CounterKind::Lore, count.clone());
        });
        self.reach_chapters(saga, self.lore_counters_on(saga) - 1, &qty);
        self.decision_log
            .push(Decision::ChooseFace { choice_index });
        Ok(())
    }
}
