use crate::catalog::TokenDef;
use crate::object::GroupId;
use crate::qty::Qty;
use crate::zone::ZoneId;
use serde::{Deserialize, Serialize};

/// Indicates game termination details.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct GameOver {
    pub winner: Option<usize>,
    pub reason: String,
}

/// A request from the engine for a player to make a choice.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum DecisionRequest {
    Mulligan {
        seat: usize,
        mulligan_count: u32,
    },
    LondonMulliganBottom {
        seat: usize,
        count: usize,
        cards: Vec<GroupId>,
    },
    Priority {
        seat: usize,
        can_play_land: bool,
        legal_lands: Vec<GroupId>,
    },
    DiscardToHandSize {
        seat: usize,
        count: usize,
        cards: Vec<GroupId>,
    },
    GameOver(GameOver),
}

impl DecisionRequest {
    pub fn seat(&self) -> Option<usize> {
        match self {
            DecisionRequest::Mulligan { seat, .. } => Some(*seat),
            DecisionRequest::LondonMulliganBottom { seat, .. } => Some(*seat),
            DecisionRequest::Priority { seat, .. } => Some(*seat),
            DecisionRequest::DiscardToHandSize { seat, .. } => Some(*seat),
            DecisionRequest::GameOver(_) => None,
        }
    }
}

/// A decision submitted by a player or sandbox tool.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "action",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Decision {
    Keep,
    Mulligan,
    LondonMulliganBottom {
        card_ids: Vec<GroupId>,
    },
    PassPriority,
    PlayLand {
        group_id: GroupId,
    },
    Discard {
        card_ids: Vec<GroupId>,
    },
    CreateTokens {
        seat: usize,
        definition: TokenDef,
        qty: Qty,
    },
    MoveObjects {
        from_zone: ZoneId,
        to_zone: ZoneId,
        group_id: GroupId,
        qty: Qty,
    },
    SetLife {
        seat: usize,
        life: Qty,
    },
}

/// Errors when an invalid decision is submitted.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum DecisionError {
    #[error("Not this seat's turn to decide")]
    WrongSeat,
    #[error("Invalid decision for current state: {0}")]
    InvalidDecision(String),
    #[error("Game is already over")]
    GameAlreadyOver,
    #[error("Object not found: {0}")]
    ObjectNotFound(u64),
    #[error("Insufficient quantity")]
    InsufficientQuantity,
    #[error("Zone error: {0}")]
    ZoneError(String),
}
