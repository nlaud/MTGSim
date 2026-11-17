use crate::catalog::TokenDef;
use crate::qty::Qty;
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
    pub counters: BTreeMap<String, u32>,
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
        }
    }
}

/// A counted group of identical objects within a zone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct Group {
    pub id: GroupId,
    pub state: ObjectState,
    pub qty: Qty,
    pub pinned: bool,
}

impl Group {
    pub fn new(id: GroupId, state: ObjectState, qty: Qty) -> Self {
        Self {
            id,
            state,
            qty,
            pinned: false,
        }
    }

    pub fn new_pinned(id: GroupId, state: ObjectState) -> Self {
        Self {
            id,
            state,
            qty: Qty::ONE,
            pinned: true,
        }
    }
}
