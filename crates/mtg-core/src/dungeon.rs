//! Dungeon cards and venturing into the dungeon (rule 309, rule 701.49).
//!
//! A dungeon card begins outside the game and is brought into the command zone by the first
//! venture. The venture marker is the `venture_room` of the card in the command zone. Moving the
//! marker into a room triggers that room's ability, which goes on the stack like any trigger.

use crate::decision::{Decision, DecisionError, DecisionRequest};
use crate::game::Game;
use crate::object::{GroupId, ObjectKind, ObjectState, PlayerId};
use crate::qty::Qty;
use crate::triggers::PendingTrigger;
use crate::zone::{ObjectSnapshot, ZoneId};
use mtg_ir::card_type::CardType;
use mtg_ir::trigger::{PlayerFilter, StepPattern, Trigger, TriggeredAbility};
use serde::{Deserialize, Serialize};

/// A dungeon card in the command zone with the room of its venture marker, for the table
/// (rule 309.4).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct DungeonView {
    /// The dungeon card in the command zone.
    pub group: GroupId,
    pub owner: usize,
    pub card_id: String,
    pub name: String,
    /// The room the venture marker is in, an index into `rooms`.
    pub room: usize,
    pub rooms: Vec<RoomView>,
}

/// A room of a dungeon card: its name, the rooms its arrows point to and whether the engine
/// can carry out its ability.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct RoomView {
    pub name: String,
    pub exits: Vec<usize>,
    /// False when the text of the room ability is not supported yet, so it does nothing.
    pub works: bool,
}

impl Game {
    /// The dungeon cards in the command zone, for the views.
    pub fn dungeon_views(&self) -> Vec<DungeonView> {
        self.command
            .groups
            .iter()
            .filter_map(|g| {
                let room = g.state.venture_room?;
                let ObjectKind::Card(card_id) = &g.state.kind else {
                    return None;
                };
                let def = self.get_card_def(&g.state.kind)?;
                Some(DungeonView {
                    group: g.id,
                    owner: g.state.owner.0,
                    card_id: card_id.clone(),
                    name: def.name.clone(),
                    room,
                    rooms: def
                        .face
                        .rooms
                        .iter()
                        .map(|r| RoomView {
                            name: r.name.clone(),
                            exits: r.exits.clone(),
                            works: !r.effects.is_empty(),
                        })
                        .collect(),
                })
            })
            .collect()
    }

    /// The dungeon card a seat owns in the command zone, with the room its marker is in
    /// (rule 309.3).
    pub(crate) fn dungeon_of(&self, seat: usize) -> Option<(GroupId, usize)> {
        self.command.groups.iter().find_map(|g| {
            let room = g.state.venture_room?;
            (g.state.owner == PlayerId(seat) && self.is_dungeon_card(&g.state.kind))
                .then_some((g.id, room))
        })
    }

    fn is_dungeon_card(&self, kind: &ObjectKind) -> bool {
        self.get_card_def(kind)
            .is_some_and(|d| d.face.card_types.contains(&CardType::Dungeon))
    }

    fn dungeon_exits(&self, dungeon: GroupId, room: usize) -> Vec<usize> {
        self.command
            .find(dungeon)
            .and_then(|g| self.get_card_def(&g.state.kind))
            .and_then(|d| d.face.rooms.get(room).map(|r| r.exits.clone()))
            .unwrap_or_default()
    }

    /// The seat ventures into the dungeon (rules 701.49a, 309.5).
    pub(crate) fn venture(&mut self, seat: usize) {
        self.venture_into(seat, None);
    }

    /// The seat ventures into the dungeon or a named dungeon type (rules 701.49a, 701.49d).
    pub(crate) fn venture_into(&mut self, seat: usize, subtype: Option<&str>) {
        match self.dungeon_of(seat) {
            None => self.start_dungeon(seat, subtype),
            Some((dungeon, room)) => {
                let exits = self.dungeon_exits(dungeon, room);
                match exits[..] {
                    // Rule 309.5b: the marker is on the bottommost room.
                    [] => {
                        self.remove_dungeon(dungeon);
                        self.start_dungeon(seat, subtype);
                    }
                    [only] => self.enter_room(seat, dungeon, only),
                    _ => {
                        self.pending_request = Some(DecisionRequest::ChooseRoom {
                            seat,
                            dungeon,
                            options: exits,
                        });
                    }
                }
            }
        }
    }

    /// Brings a dungeon card the seat owns into the command zone (rules 309.2a, 701.49d).
    fn start_dungeon(&mut self, seat: usize, subtype: Option<&str>) {
        let mut options: Vec<String> = Vec::new();
        for id in &self.players[seat].dungeons_outside {
            let matches_subtype = self.catalog.peek(id).is_some_and(|def| match subtype {
                Some(want) => def
                    .face
                    .subtypes
                    .iter()
                    .any(|s| s.eq_ignore_ascii_case(want)),
                None => !def
                    .face
                    .subtypes
                    .iter()
                    .any(|s| mtg_ir::card_type::is_dungeon_type(s)),
            });
            if matches_subtype && !options.contains(id) {
                options.push(id.clone());
            }
        }
        // Rule 205.3p: the dungeon with a dungeon type is a card each player has outside the
        // game for the effects that name it, whether or not their deck lists it.
        if options.is_empty()
            && let Some(want) = subtype
        {
            options = self.catalog.dungeons_of_type(want);
        }
        match options.len() {
            0 => {}
            1 => self.bring_dungeon_into_game(seat, &options[0]),
            _ => self.pending_request = Some(DecisionRequest::ChooseDungeon { seat, options }),
        }
    }

    fn bring_dungeon_into_game(&mut self, seat: usize, card_id: &str) {
        if let Some(at) = self.players[seat]
            .dungeons_outside
            .iter()
            .position(|c| c == card_id)
        {
            self.players[seat].dungeons_outside.remove(at);
        }
        // Rule 309.4a: the marker starts on the topmost room.
        let mut state = ObjectState::new_card(card_id, PlayerId(seat));
        state.venture_room = Some(0);
        let gid = self.gen_group_id();
        self.command.insert(state, Qty::ONE, false, gid);
        self.queue_room_ability(seat, gid, 0);
    }

    fn enter_room(&mut self, seat: usize, dungeon: GroupId, room: usize) {
        if let Some(g) = self.command.find_mut(dungeon) {
            g.state.venture_room = Some(room);
        }
        self.queue_room_ability(seat, dungeon, room);
    }

    /// Rule 309.4c: moving the marker into a room triggers the ability of the room. Its
    /// controller is the player who moved the marker.
    fn queue_room_ability(&mut self, seat: usize, dungeon: GroupId, room: usize) {
        let Some(group) = self.command.find(dungeon) else {
            return;
        };
        let state = group.state.clone();
        let card_id = match &state.kind {
            ObjectKind::Card(id) => id.clone(),
            _ => return,
        };
        let Some(effects) = self
            .get_card_def(&state.kind)
            .and_then(|d| d.face.rooms.get(room).map(|r| r.effects.clone()))
        else {
            return;
        };
        self.pending_triggers.push(PendingTrigger {
            source_group_id: dungeon,
            source_card_id: Some(card_id),
            source_snapshot: Some(Box::new(ObjectSnapshot {
                old_group_id: dungeon,
                state,
                zone: ZoneId::Command,
                types: None,
            })),
            ability_index: room,
            // The trigger condition is not printed on the card, so nothing ever matches this
            // one: it only describes the ability that is already on its way to the stack.
            ability: TriggeredAbility {
                trigger: Trigger::Phase {
                    step: StepPattern::BeginningOfUpkeep,
                    whose: PlayerFilter::You,
                },
                effects,
                optional: false,
                intervening_if: None,
                limit: None,
            },
            controller: seat,
            trigger_context: Default::default(),
            qty: Qty::ONE,
            ordered: false,
            x_value: None,
            granter: None,
            copy_link: None,
        });
    }

    /// The dungeon card leaves the game and its owner completes the dungeon (rule 309.7).
    fn remove_dungeon(&mut self, dungeon: GroupId) {
        let Some(at) = self.command.groups.iter().position(|g| g.id == dungeon) else {
            return;
        };
        let state = self.command.groups.remove(at).state;
        let owner = &mut self.players[state.owner.0];
        owner.dungeons_completed += 1;
        // It is outside the game again, so its owner can venture into it once more (rule 309.2a).
        if let ObjectKind::Card(id) = state.kind {
            owner.dungeons_outside.push(id);
        }
    }

    /// The state-based action of rule 309.6: a dungeon whose marker is on its bottommost room
    /// is removed from the game, unless one of its room abilities is still waiting or on the
    /// stack. Returns true when a dungeon was removed.
    pub(crate) fn remove_finished_dungeons(&mut self) -> bool {
        let done: Vec<GroupId> = self
            .command
            .groups
            .iter()
            .filter(|g| {
                g.state
                    .venture_room
                    .is_some_and(|room| self.dungeon_exits(g.id, room).is_empty())
                    && !self.dungeon_ability_pending(g.id)
            })
            .map(|g| g.id)
            .collect();
        for gid in &done {
            self.remove_dungeon(*gid);
        }
        !done.is_empty()
    }

    fn dungeon_ability_pending(&self, dungeon: GroupId) -> bool {
        self.pending_triggers
            .iter()
            .any(|t| t.source_group_id == dungeon)
            || self.stack.runs.iter().any(|g| {
                matches!(&g.state.kind, ObjectKind::Ability(ab) if ab.source_group_id == dungeon)
            })
    }

    fn resume_after_venture_choice(&mut self) {
        if self.pending_resolution.is_some() {
            self.continue_resolution();
            self.release_pins();
        }
    }

    pub(crate) fn apply_choose_dungeon(&mut self, card_id: String) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseDungeon { seat, options }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing a dungeon".to_string(),
            ));
        };
        if !options.contains(&card_id) {
            return Err(DecisionError::InvalidDecision(
                "That dungeon is not one of the choices".to_string(),
            ));
        }
        self.pending_request = None;
        self.bring_dungeon_into_game(seat, &card_id);
        self.decision_log.push(Decision::ChooseDungeon { card_id });
        self.resume_after_venture_choice();
        Ok(())
    }

    pub(crate) fn apply_choose_room(&mut self, room: usize) -> Result<(), DecisionError> {
        let Some(DecisionRequest::ChooseRoom {
            seat,
            dungeon,
            options,
        }) = self.pending_request.clone()
        else {
            return Err(DecisionError::InvalidDecision(
                "Not choosing a room".to_string(),
            ));
        };
        if !options.contains(&room) {
            return Err(DecisionError::InvalidDecision(
                "That room is not one of the choices".to_string(),
            ));
        }
        self.pending_request = None;
        self.enter_room(seat, dungeon, room);
        self.decision_log.push(Decision::ChooseRoom { room });
        self.resume_after_venture_choice();
        Ok(())
    }
}
