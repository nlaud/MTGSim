use crate::events::CombatDamageEvent;
use crate::mana_pool::ManaPool;
use crate::object::{Group, GroupId, ObjectKind, TargetChoice};
use crate::qty::Qty;
use crate::turn::{Phase, Step};
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::CounterKind;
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
    pub counters: BTreeMap<CounterKind, Qty>,
    pub marked_damage: i32,
    pub power_modifier: i32,
    pub toughness_modifier: i32,
    pub granted_keywords: Vec<KeywordId>,
    pub targets: Vec<TargetChoice>,
    pub attacking: Option<usize>,
    pub blocking: Option<GroupId>,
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
                marked_damage: g.state.marked_damage,
                power_modifier: g.state.power_modifier,
                toughness_modifier: g.state.toughness_modifier,
                granted_keywords: g.state.granted_keywords.clone(),
                targets: g.state.targets.clone(),
                attacking: g.state.attacking,
                blocking: g.state.blocking,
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
    pub mana_pool: ManaPool,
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
    pub combat_damage_events: Vec<CombatDamageEvent>,
    /// Whether the last change to the stack was an object resolving, rather than an object
    /// going on it. A client that passes priority for a player holds it after a resolution.
    pub stack_just_resolved: bool,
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
    pub mana_pool: ManaPool,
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
    pub combat_damage_events: Vec<CombatDamageEvent>,
    /// Whether the last change to the stack was an object resolving, rather than an object
    /// going on it. A client that passes priority for a player holds it after a resolution.
    pub stack_just_resolved: bool,
    pub log: Vec<String>,
    pub decision_index: usize,
}
