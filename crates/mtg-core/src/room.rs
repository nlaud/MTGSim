//! Rooms: split permanents with a shared type line and unlocked designations (rule 709.5).

use crate::decision::{Decision, DecisionError, DecisionRequest, SpecialActionKind};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::{ResolutionContext, StepResult};
use crate::turn::Step;
use mtg_ir::effect::Effect;
use mtg_ir::mana::ManaCost;

impl Game {
    /// The unlocked designations of a Room permanent, or None when it is not one.
    fn room_mask(&self, gid: GroupId) -> Option<u8> {
        let group = self.battlefield.find(gid)?;
        let is_room = self.with_card_def(&group.state.kind, |def| def.is_room())?;
        is_room.then_some(group.state.unlocked & 3)
    }

    /// The halves of a Room that are locked (0 left, 1 right).
    pub(crate) fn locked_doors(&self, gid: GroupId) -> Vec<usize> {
        match self.room_mask(gid) {
            Some(mask) => (0..2).filter(|d| mask & (1 << d) == 0).collect(),
            None => Vec::new(),
        }
    }

    /// The halves of a Room that are unlocked (0 left, 1 right).
    pub(crate) fn unlocked_doors(&self, gid: GroupId) -> Vec<usize> {
        match self.room_mask(gid) {
            Some(mask) => (0..2).filter(|d| mask & (1 << d) != 0).collect(),
            None => Vec::new(),
        }
    }

    /// The unlock cost of a half: its mana cost (rule 709.5e).
    pub(crate) fn unlock_cost(&self, gid: GroupId, door: usize) -> Option<ManaCost> {
        let group = self.battlefield.find(gid)?;
        let def = self.get_card_def(&group.state.kind)?;
        def.faces.get(door)?.mana_cost.clone()
    }

    /// Whether a seat may pay the unlock cost of a half now: with priority and an empty stack
    /// during a main phase of its own turn (rule 709.5e).
    pub(crate) fn unlock_action_legal(&self, seat: usize, gid: GroupId, door: usize) -> bool {
        let Some(group) = self.battlefield.find(gid) else {
            return false;
        };
        self.effective_controller(group) == seat
            && seat == self.active_player
            && matches!(self.step, Step::PreCombatMain | Step::PostCombatMain)
            && self.stack.runs.is_empty()
            && self.locked_doors(gid).contains(&door)
            && self
                .unlock_cost(gid, door)
                .is_some_and(|cost| self.can_afford(seat, &cost))
    }

    /// Gives the unlocked designation to a half, with the events that abilities watch for
    /// (rules 709.5f, 709.5h and 709.5i).
    pub(crate) fn unlock_door(&mut self, gid: GroupId, door: usize) {
        let Some(mask) = self.room_mask(gid) else {
            return;
        };
        let bit = 1u8 << door;
        if mask & bit != 0 {
            return;
        }
        let one = Qty::ONE;
        let gid = self
            .modify_battlefield_state(gid, &one, |s| s.unlocked |= bit)
            .unwrap_or(gid);
        self.game_events.push(GameEvent {
            kind: GameEventKind::DoorUnlocked { object: gid, door },
            qty: Qty::ONE,
        });
        if mask | bit == 3 {
            self.game_events.push(GameEvent {
                kind: GameEventKind::FullyUnlocked { object: gid },
                qty: Qty::ONE,
            });
        }
    }

    /// Removes the unlocked designation from a half (rule 709.5g).
    pub(crate) fn lock_door(&mut self, gid: GroupId, door: usize) {
        let Some(mask) = self.room_mask(gid) else {
            return;
        };
        let bit = 1u8 << door;
        if mask & bit == 0 {
            return;
        }
        let one = Qty::ONE;
        self.modify_battlefield_state(gid, &one, |s| s.unlocked &= !bit);
    }

    /// The events of a Room that entered with a half unlocked because it was cast (rule 709.5h).
    pub(crate) fn push_room_entry_events(&mut self, gid: GroupId) {
        let Some(mask) = self.room_mask(gid) else {
            return;
        };
        for door in 0..2usize {
            if mask & (1 << door) != 0 {
                self.game_events.push(GameEvent {
                    kind: GameEventKind::DoorUnlocked { object: gid, door },
                    qty: Qty::ONE,
                });
            }
        }
    }

    /// Takes a special action of a card or permanent (rule 116.2).
    pub(crate) fn apply_special_action(
        &mut self,
        group_id: GroupId,
        action: SpecialActionKind,
    ) -> Result<(), DecisionError> {
        let Some(DecisionRequest::Priority { seat, actions, .. }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "A special action needs priority".to_string(),
            ));
        };
        if !actions.contains(&crate::decision::PriorityAction::Special { group_id, action }) {
            return Err(DecisionError::InvalidDecision(
                "That special action is not legal now".to_string(),
            ));
        }
        let done = match action {
            SpecialActionKind::UnlockDoor { door } => {
                let cost = self
                    .unlock_cost(group_id, door)
                    .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
                let paid = self.pay_for_special(seat, &cost, group_id, action)?;
                if paid {
                    self.unlock_door(group_id, door);
                }
                paid
            }
            SpecialActionKind::TurnFaceUp => self.turn_face_up_by_cost(seat, group_id)?,
            SpecialActionKind::UseAbility { ability_index } => {
                self.use_special_ability(seat, group_id, ability_index)?
            }
            SpecialActionKind::EndEffect => self.end_effect_by_cost(seat, group_id)?,
        };
        if done {
            self.decision_log.push(Decision::Special {
                group_id,
                special: action,
            });
        }
        Ok(())
    }

    /// An unlock or lock effect: the controller picks the half when both qualify (rules 709.5f
    /// and 709.5g).
    pub(crate) fn action_room_door(
        &mut self,
        eff: &Effect,
        controller: usize,
        context: &mut ResolutionContext,
        _step_res: &mut StepResult,
    ) {
        let (target, unlock) = match eff {
            Effect::UnlockDoor { target } => (target, true),
            Effect::LockDoor { target } => (target, false),
            _ => return,
        };
        let affected = self.get_affected_groups(target, controller, context);
        for (gid, _qty, _state) in affected {
            let doors = if unlock {
                self.locked_doors(gid)
            } else {
                self.unlocked_doors(gid)
            };
            match doors.len() {
                0 => {}
                1 => self.change_door(gid, doors[0], unlock),
                _ => {
                    context.pending_door = Some((gid, unlock));
                    self.pending_request = Some(DecisionRequest::ChooseDoor {
                        seat: controller,
                        group_id: gid,
                        doors,
                        unlock,
                    });
                    return;
                }
            }
        }
    }

    fn change_door(&mut self, gid: GroupId, door: usize, unlock: bool) {
        if unlock {
            self.unlock_door(gid, door);
        } else {
            self.lock_door(gid, door);
        }
    }

    pub(crate) fn apply_choose_door(&mut self, door: usize) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseDoor {
            group_id,
            doors,
            unlock,
            ..
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing a door".to_string(),
            ));
        };
        if !doors.contains(&door) {
            return Err(DecisionError::InvalidDecision(
                "That half cannot be chosen".to_string(),
            ));
        }
        self.decision_log.push(Decision::ChooseDoor { door });
        self.pending_request = None;
        if let Some(res) = self.pending_resolution.as_mut() {
            res.context.pending_door = None;
        }
        self.change_door(group_id, door, unlock);
        if self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }
}
