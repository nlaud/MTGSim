use crate::decision::{Decision, DecisionRequest};
use crate::game::Game;
use crate::object::GroupId;
use crate::replacement::{PendingEnterCopy, PendingEvent};
use mtg_ir::ChosenValue;
use mtg_ir::card_type::CardType;

impl Game {
    pub(crate) fn ask_protector(
        &mut self,
        battle: GroupId,
        controller: usize,
        candidates: &[usize],
    ) {
        let source_name = self
            .battlefield
            .find(battle)
            .map(|g| self.permanent_name(&g.state))
            .unwrap_or_default();
        self.pending_protector = Some(battle);
        self.pending_request = Some(DecisionRequest::ChooseNamed {
            seat: controller,
            object: battle,
            options: candidates
                .iter()
                .map(|&seat| ChosenValue::Player { seat })
                .collect(),
            words: Vec::new(),
            choice_kind: Some(mtg_ir::NamedChoiceKind::Protector),
            source_name,
            text: "Choose a protector.".to_string(),
        });
    }

    pub(crate) fn ask_entering_protector(
        &mut self,
        event: PendingEvent,
        battle: GroupId,
        controller: usize,
    ) -> Option<PendingEvent> {
        let Some(group) = self.battlefield.find(battle) else {
            return Some(event);
        };
        let (is_battle, siege) = self.with_characteristics(group, |c| {
            (
                c.card_types.contains(&CardType::Battle),
                c.subtypes.iter().any(|s| s.eq_ignore_ascii_case("Siege")),
            )
        });
        if !is_battle || group.state.protector.is_some() {
            return Some(event);
        }
        let candidates = self.protector_candidates(controller, siege);
        match candidates[..] {
            [] => Some(event),
            [only] => {
                self.set_protector(battle, only);
                Some(event)
            }
            _ => {
                self.ask_protector(battle, controller, &candidates);
                self.pending_enter_copy = Some(PendingEnterCopy {
                    event,
                    exceptions: Vec::new(),
                    candidates: Vec::new(),
                    choice_options: Vec::new(),
                    held_counters: Vec::new(),
                    held_linked: Vec::new(),
                });
                None
            }
        }
    }

    pub(crate) fn set_protector(&mut self, battle: GroupId, seat: usize) {
        if let Some(group) = self.battlefield.find_mut(battle) {
            group.state.protector = Some(seat);
        }
    }

    pub(crate) fn apply_choose_protector(&mut self, battle: GroupId, seat: usize, choice: usize) {
        self.set_protector(battle, seat);
        self.pending_request = None;
        self.decision_log
            .push(Decision::ChooseNamed { choice, name: None });
        if let Some(pending) = self.pending_enter_copy.take() {
            self.execute_final_event(pending.event);
            self.after_enter_answer();
            self.priority_player = Some(self.active_player);
            self.consecutive_passes = 0;
        }
    }
}
