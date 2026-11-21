use crate::continuous::{ComputedCharacteristics, EffectId};
use crate::events::CombatDamageEvent;
use crate::mana_pool::ManaPool;
use crate::object::{Group, GroupId, ObjectKind, TargetChoice};
use crate::qty::Qty;
use crate::turn::{Phase, Step};
use mtg_ir::Ability;
use mtg_ir::card_type::{CardType, SuperType};
use mtg_ir::keyword::KeywordId;
use mtg_ir::mana::Color;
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
    pub effective_power: Option<i32>,
    pub effective_toughness: Option<i32>,
    pub effective_keywords: Vec<KeywordId>,
    #[serde(default)]
    pub applied_effects: Vec<EffectId>,
    pub targets: Vec<TargetChoice>,
    pub attacking: Option<usize>,
    pub blocking: Option<GroupId>,
    #[serde(default)]
    pub attached_to: Option<GroupId>,
    #[serde(default)]
    pub trace: Vec<crate::continuous::LayerTraceStep>,
    #[serde(default)]
    pub abilities: Vec<Ability>,
    #[serde(default)]
    pub card_types: Vec<CardType>,
    #[serde(default)]
    pub supertypes: Vec<SuperType>,
    #[serde(default)]
    pub subtypes: Vec<String>,
    #[serde(default)]
    pub colors: Vec<Color>,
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
        Self::from_group_with_characteristics(g, None)
    }

    pub fn from_group_with_characteristics(
        g: &Group,
        chars: Option<&ComputedCharacteristics>,
    ) -> Self {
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
                controller: chars.map(|c| c.controller).unwrap_or(g.state.controller.0),
                tapped: g.state.tapped,
                face_down: g.state.face_down,
                summoning_sick: g.state.summoning_sick,
                counters: g.state.counters.clone(),
                marked_damage: g.state.marked_damage,
                effective_power: chars.and_then(|c| c.power),
                effective_toughness: chars.and_then(|c| c.toughness),
                effective_keywords: chars.map(|c| c.keywords.clone()).unwrap_or_default(),
                applied_effects: g.state.applied_effects.clone(),
                targets: g.state.targets.clone(),
                attacking: g.state.attacking,
                blocking: g.state.blocking,
                attached_to: g.state.attached_to,
                trace: chars.map(|c| c.trace.clone()).unwrap_or_default(),
                abilities: chars.map(|c| c.abilities.clone()).unwrap_or_default(),
                card_types: chars.map(|c| c.card_types.clone()).unwrap_or_default(),
                supertypes: chars.map(|c| c.supertypes.clone()).unwrap_or_default(),
                subtypes: chars.map(|c| c.subtypes.clone()).unwrap_or_default(),
                colors: chars.map(|c| c.colors.clone()).unwrap_or_default(),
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
