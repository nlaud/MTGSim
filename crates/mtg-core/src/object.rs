use crate::catalog::TokenDef;
use crate::qty::Qty;
use mtg_ir::keyword::KeywordId;
use mtg_ir::obj_ref::CounterKind;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Player / seat index in the game.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[ts(export)]
pub struct PlayerId(pub usize);

impl From<usize> for PlayerId {
    #[inline]
    fn from(id: usize) -> Self {
        PlayerId(id)
    }
}

impl fmt::Display for PlayerId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Seat({})", self.0)
    }
}

/// Unique identifier for a counted group in a zone.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[ts(export)]
pub struct GroupId(#[ts(type = "number")] pub u64);

impl From<u64> for GroupId {
    #[inline]
    fn from(id: u64) -> Self {
        GroupId(id)
    }
}

impl fmt::Display for GroupId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Group({})", self.0)
    }
}

/// The nature of an object: a card from the catalog or a token definition.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum ObjectKind {
    Card(String),
    Token(TokenDef),
}

/// A target chosen when casting a spell or activating an ability.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize, ts_rs::TS,
)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum TargetChoice {
    Object(GroupId),
    Player(PlayerId),
}

/// The full state that decides whether two objects are identical.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ObjectState {
    pub kind: ObjectKind,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub tapped: bool,
    pub face_down: bool,
    pub summoning_sick: bool,
    pub counters: BTreeMap<CounterKind, Qty>,
    pub marked_damage: i32,
    pub deathtouch_damage: bool,
    pub power_modifier: i32,
    pub toughness_modifier: i32,
    pub granted_keywords: Vec<KeywordId>,
    pub targets: Vec<TargetChoice>,
    pub attacking: Option<usize>,
    pub blocking: Option<GroupId>,
}

impl ObjectState {
    pub fn new_card(card_id: impl Into<String>, owner: PlayerId) -> Self {
        Self {
            kind: ObjectKind::Card(card_id.into()),
            owner,
            controller: owner,
            tapped: false,
            face_down: false,
            summoning_sick: false,
            counters: BTreeMap::new(),
            marked_damage: 0,
            deathtouch_damage: false,
            power_modifier: 0,
            toughness_modifier: 0,
            granted_keywords: Vec::new(),
            targets: Vec::new(),
            attacking: None,
            blocking: None,
        }
    }

    pub fn new_token(token: TokenDef, owner: PlayerId) -> Self {
        Self {
            kind: ObjectKind::Token(token),
            owner,
            controller: owner,
            tapped: false,
            face_down: false,
            summoning_sick: true,
            counters: BTreeMap::new(),
            marked_damage: 0,
            deathtouch_damage: false,
            power_modifier: 0,
            toughness_modifier: 0,
            granted_keywords: Vec::new(),
            targets: Vec::new(),
            attacking: None,
            blocking: None,
        }
    }

    pub fn effective_power(&self, base_power: i32) -> i32 {
        let p1 = self
            .counters
            .get(&CounterKind::P1P1)
            .and_then(|q| q.to_i64())
            .unwrap_or(0) as i32;
        let m1 = self
            .counters
            .get(&CounterKind::M1M1)
            .and_then(|q| q.to_i64())
            .unwrap_or(0) as i32;
        base_power + self.power_modifier + p1 - m1
    }

    pub fn effective_toughness(&self, base_toughness: i32) -> i32 {
        let p1 = self
            .counters
            .get(&CounterKind::P1P1)
            .and_then(|q| q.to_i64())
            .unwrap_or(0) as i32;
        let m1 = self
            .counters
            .get(&CounterKind::M1M1)
            .and_then(|q| q.to_i64())
            .unwrap_or(0) as i32;
        base_toughness + self.toughness_modifier + p1 - m1
    }
}

/// A counted group of identical objects within a zone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Group {
    pub id: GroupId,
    pub qty: Qty,
    pub pinned: bool,
    pub state: ObjectState,
}

impl Group {
    pub fn new(id: GroupId, qty: Qty, state: ObjectState) -> Self {
        Self {
            id,
            qty,
            pinned: false,
            state,
        }
    }

    pub fn pinned(id: GroupId, state: ObjectState) -> Self {
        Self {
            id,
            qty: Qty::ONE,
            pinned: true,
            state,
        }
    }
}
