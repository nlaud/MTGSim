use crate::object::{Group, GroupId, ObjectKind};
use crate::qty::Qty;
use crate::turn::{Phase, Step};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Sanitized view of an object's state where hidden information is obscured.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ObjectViewState {
    pub kind: Option<ObjectKind>,
    pub owner: usize,
    pub controller: usize,
    pub tapped: bool,
    pub face_down: bool,
    pub summoning_sick: bool,
    pub counters: BTreeMap<String, u32>,
}

/// Sanitized view of a counted group.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct GroupView {
    pub id: GroupId,
    pub qty: Qty,
    pub pinned: bool,
    pub state: ObjectViewState,
}

impl GroupView {
    pub fn from_group(g: &Group) -> Self {
        Self {
            id: g.id,
            qty: g.qty.clone(),
            pinned: g.pinned,
            state: ObjectViewState {
                kind: if g.state.face_down {
                    None
                } else {
                    Some(g.state.kind.clone())
                },
                owner: g.state.owner.0,
                controller: g.state.controller.0,
                tapped: g.state.tapped,
                face_down: g.state.face_down,
                summoning_sick: g.state.summoning_sick,
                counters: g.state.counters.clone(),
            },
        }
    }
}

/// A player's state visible from a specific seat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PlayerSeatView {
    pub seat: usize,
    pub life: Qty,
    pub hand_count: Qty,
    pub hand: Option<Vec<GroupView>>,
    pub library_count: Qty,
    pub graveyard: Vec<GroupView>,
}

/// Complete game view visible to a single seat (with hidden info masked).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SeatView {
    pub viewer_seat: usize,
    pub turn_number: u32,
    pub active_player: usize,
    pub priority_player: Option<usize>,
    pub phase: Phase,
    pub step: Step,
    pub players: Vec<PlayerSeatView>,
    pub battlefield: Vec<GroupView>,
    pub stack: Vec<GroupView>,
    pub exile: Vec<GroupView>,
    pub command: Vec<GroupView>,
    pub log: Vec<String>,
    pub decision_index: usize,
}

/// A player's full state in a full-information view.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PlayerFullView {
    pub seat: usize,
    pub life: Qty,
    pub hand: Vec<Group>,
    pub library: Vec<Group>,
    pub graveyard: Vec<Group>,
}

/// Full game view exposing all information (omniscient / server / debug view).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct FullView {
    pub turn_number: u32,
    pub active_player: usize,
    pub priority_player: Option<usize>,
    pub phase: Phase,
    pub step: Step,
    pub players: Vec<PlayerFullView>,
    pub battlefield: Vec<Group>,
    pub stack: Vec<Group>,
    pub exile: Vec<Group>,
    pub command: Vec<Group>,
    pub log: Vec<String>,
    pub decision_index: usize,
}
