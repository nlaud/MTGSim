use crate::decision::{Decision, DecisionError, DecisionRequest, SpecialActionKind};
use crate::events::{GameEvent, GameEventKind};
use crate::game::Game;
use crate::mana_by_hand::Payment;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::resolution::{PendingResolutionChoice, ResolutionContext, StepResult};
use crate::turn::Step;
use mtg_ir::effect::Effect;
use mtg_ir::mana::ManaCost;
use serde::{Deserialize, Serialize};

/// A half of a Room (rule 709.5). The protocol sends a door as the index of its face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(into = "usize", try_from = "usize")]
pub enum Door {
    Left,
    Right,
}

impl Door {
    pub const BOTH: [Door; 2] = [Door::Left, Door::Right];

    pub fn face(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Door::Left => "left",
            Door::Right => "right",
        }
    }
}

impl From<Door> for usize {
    fn from(door: Door) -> usize {
        door.face()
    }
}

impl TryFrom<usize> for Door {
    type Error = String;

    fn try_from(face: usize) -> Result<Self, Self::Error> {
        Door::BOTH
            .get(face)
            .copied()
            .ok_or_else(|| format!("A Room has a left and a right door, not door {face}"))
    }
}

/// Which halves of a Room have the unlocked designation (rule 709.5c), and whether the Room is
/// a permanent, which has only its unlocked halves. Saved games keep it as a bit set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub struct RoomDoors {
    left_unlocked: bool,
    right_unlocked: bool,
    permanent: bool,
}

impl RoomDoors {
    const LEFT_BIT: u8 = 1;
    const RIGHT_BIT: u8 = 2;
    const PERMANENT_BIT: u8 = 4;

    /// The doors of a Room permanent as it enters, with the half it was cast as unlocked
    /// (rule 709.5d).
    pub fn entering(cast_half: Option<Door>) -> Self {
        let mut doors = RoomDoors {
            permanent: true,
            ..RoomDoors::default()
        };
        if let Some(door) = cast_half {
            doors.set(door, true);
        }
        doors
    }

    pub fn is_permanent(self) -> bool {
        self.permanent
    }

    pub fn is_unlocked(self, door: Door) -> bool {
        match door {
            Door::Left => self.left_unlocked,
            Door::Right => self.right_unlocked,
        }
    }

    pub fn is_fully_unlocked(self) -> bool {
        self.left_unlocked && self.right_unlocked
    }

    pub fn set(&mut self, door: Door, unlocked: bool) {
        match door {
            Door::Left => self.left_unlocked = unlocked,
            Door::Right => self.right_unlocked = unlocked,
        }
    }

    pub fn unlocked(self) -> impl Iterator<Item = Door> {
        Door::BOTH.into_iter().filter(move |d| self.is_unlocked(*d))
    }

    pub fn locked(self) -> impl Iterator<Item = Door> {
        Door::BOTH
            .into_iter()
            .filter(move |d| !self.is_unlocked(*d))
    }

    /// The index of the face of a Room permanent in `CardDef::room_faces`: no half, the left
    /// half, the right half, then both.
    pub fn room_face(self) -> usize {
        usize::from(self.left_unlocked) + 2 * usize::from(self.right_unlocked)
    }

    /// The unlocked halves alone, as the view sends them.
    pub fn unlocked_bits(self) -> u8 {
        u8::from(self) & (Self::LEFT_BIT | Self::RIGHT_BIT)
    }
}

impl From<u8> for RoomDoors {
    fn from(bits: u8) -> Self {
        RoomDoors {
            left_unlocked: bits & Self::LEFT_BIT != 0,
            right_unlocked: bits & Self::RIGHT_BIT != 0,
            permanent: bits & Self::PERMANENT_BIT != 0,
        }
    }
}

impl From<RoomDoors> for u8 {
    fn from(doors: RoomDoors) -> u8 {
        let bit = |set: bool, bit: u8| if set { bit } else { 0 };
        bit(doors.left_unlocked, RoomDoors::LEFT_BIT)
            | bit(doors.right_unlocked, RoomDoors::RIGHT_BIT)
            | bit(doors.permanent, RoomDoors::PERMANENT_BIT)
    }
}

impl Game {
    fn room_doors(&self, gid: GroupId) -> Option<RoomDoors> {
        let group = self.battlefield.find(gid)?;
        let is_room = self.with_card_def(&group.state.kind, |def| def.is_room())?;
        is_room.then_some(group.state.room)
    }

    pub(crate) fn locked_doors(&self, gid: GroupId) -> Vec<Door> {
        self.room_doors(gid)
            .map_or_else(Vec::new, |doors| doors.locked().collect())
    }

    pub(crate) fn unlocked_doors(&self, gid: GroupId) -> Vec<Door> {
        self.room_doors(gid)
            .map_or_else(Vec::new, |doors| doors.unlocked().collect())
    }

    pub(crate) fn unlock_cost(&self, gid: GroupId, door: Door) -> Option<ManaCost> {
        let group = self.battlefield.find(gid)?;
        let def = self.get_card_def(&group.state.kind)?;
        def.faces.get(door.face())?.mana_cost.clone()
    }

    pub(crate) fn unlock_action_legal(&self, seat: usize, gid: GroupId, door: Door) -> bool {
        let Some(group) = self.battlefield.find(gid) else {
            return false;
        };
        self.effective_controller(group) == seat
            && seat == self.active_player
            && matches!(self.step, Step::PreCombatMain | Step::PostCombatMain)
            && self.stack.is_empty()
            && self.locked_doors(gid).contains(&door)
            && self
                .unlock_cost(gid, door)
                .is_some_and(|cost| self.can_afford(seat, &cost))
    }

    pub(crate) fn unlock_door(&mut self, gid: GroupId, door: Door) {
        let Some(mut doors) = self.room_doors(gid) else {
            return;
        };
        if doors.is_unlocked(door) {
            return;
        }
        doors.set(door, true);
        let one = Qty::ONE;
        let gid = self
            .modify_battlefield_state(gid, &one, |s| s.room = doors)
            .unwrap_or(gid);
        self.game_events.push(GameEvent {
            kind: GameEventKind::DoorUnlocked { object: gid, door },
            qty: Qty::ONE,
        });
        if doors.is_fully_unlocked() {
            self.game_events.push(GameEvent {
                kind: GameEventKind::FullyUnlocked { object: gid },
                qty: Qty::ONE,
            });
        }
    }

    pub(crate) fn lock_door(&mut self, gid: GroupId, door: Door) {
        let Some(mut doors) = self.room_doors(gid) else {
            return;
        };
        if !doors.is_unlocked(door) {
            return;
        }
        doors.set(door, false);
        let one = Qty::ONE;
        self.modify_battlefield_state(gid, &one, |s| s.room = doors);
    }

    pub(crate) fn push_room_entry_events(&mut self, gid: GroupId) {
        for door in self.unlocked_doors(gid) {
            self.game_events.push(GameEvent {
                kind: GameEventKind::DoorUnlocked { object: gid, door },
                qty: Qty::ONE,
            });
        }
    }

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
        let payment = match action {
            SpecialActionKind::UnlockDoor { door } => {
                let cost = self
                    .unlock_cost(group_id, door)
                    .ok_or(DecisionError::ObjectNotFound(group_id.0))?;
                let payment = self.pay_for_special(seat, &cost, group_id, action)?;
                if payment == Payment::Paid {
                    self.unlock_door(group_id, door);
                }
                payment
            }
            SpecialActionKind::TurnFaceUp { cost } => {
                self.turn_face_up_by_cost(seat, group_id, cost)?
            }
            SpecialActionKind::UseAbility { ability_index } => {
                self.use_special_ability(seat, group_id, ability_index)?
            }
            SpecialActionKind::Suspend { option } => self.suspend_card(seat, group_id, option)?,
            SpecialActionKind::Foretell => self.foretell_card(seat, group_id)?,
            SpecialActionKind::Plot { option } => self.plot_card(seat, group_id, option)?,
            SpecialActionKind::EndEffect => self.end_effect_by_cost(seat, group_id)?,
        };
        if payment == Payment::Paid {
            self.decision_log.push(Decision::Special {
                group_id,
                special: action,
            });
        }
        Ok(())
    }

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
                    context.pending = Some(PendingResolutionChoice::Door { group: gid, unlock });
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

    fn change_door(&mut self, gid: GroupId, door: Door, unlock: bool) {
        if unlock {
            self.unlock_door(gid, door);
        } else {
            self.lock_door(gid, door);
        }
    }

    pub(crate) fn apply_choose_door(&mut self, door: Door) -> Result<(), DecisionError> {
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
        if let Some(res) = self.pending_resolution.as_mut()
            && matches!(
                res.context.pending,
                Some(PendingResolutionChoice::Door { .. })
            )
        {
            res.context.pending = None;
        }
        self.change_door(group_id, door, unlock);
        if self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
        }
        Ok(())
    }
}
