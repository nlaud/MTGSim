//! Read ahead: a Saga that starts on a chapter its controller chooses (rules 702.155 and 715.3b).

use crate::decision::{Decision, DecisionError, DecisionRequest, FaceOption};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use mtg_ir::ability::Ability;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::CounterKind;
use mtg_ir::trigger::{EventPattern, Trigger};

const NUMERALS: [&str; 10] = ["I", "II", "III", "IV", "V", "VI", "VII", "VIII", "IX", "X"];

impl Game {
    /// The number of the last chapter of a Saga.
    fn final_chapter(&self, saga: GroupId) -> u32 {
        let Some(group) = self.battlefield.find(saga) else {
            return 0;
        };
        let Some(def) = self.get_card_def(&group.state.kind) else {
            return 0;
        };
        def.active_face(&group.state)
            .abilities
            .iter()
            .filter_map(|ab| match ab {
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

    /// Asks the controller of a Saga with read ahead which chapter it starts on. Returns whether
    /// it asks, in which case the chapters trigger once the choice is made.
    pub(crate) fn ask_read_ahead(&mut self, saga: GroupId) -> bool {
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
                is_kicked: false,
                is_alternative: false,
                is_face_down: false,
                is_mutate: false,
                is_arrangement: false,
                is_timestamp_order: false,
                is_sticker_keeper: false,
                cost_now: None,
            })
            .collect();
        self.pending_read_ahead = Some(saga);
        self.pending_request = Some(DecisionRequest::ChooseFace {
            seat,
            spell_group_id: saga,
            options,
            cancellable: false,
        });
        true
    }

    /// The chosen chapter: the Saga has that many lore counters and only that chapter triggers,
    /// because the chapters it skipped can't trigger the turn it entered (rules 702.155a and
    /// 715.3b).
    pub(crate) fn apply_read_ahead_choice(
        &mut self,
        choice_index: usize,
    ) -> Result<(), DecisionError> {
        let Some(saga) = self.pending_read_ahead else {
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
        let chosen = choice_index + 1;
        self.pending_read_ahead = None;
        let new_gid = self
            .modify_battlefield_state(saga, &Qty::ONE, |state| {
                state
                    .counters
                    .insert(CounterKind::Lore, Qty::Small(chosen as i64));
            })
            .unwrap_or(saga);
        self.game_events.push(GameEvent {
            kind: GameEventKind::SagaChapter {
                saga: new_gid,
                chapter: Some(chosen as u32),
            },
            qty: Qty::ONE,
        });
        self.decision_log
            .push(Decision::ChooseFace { choice_index });
        Ok(())
    }
}
