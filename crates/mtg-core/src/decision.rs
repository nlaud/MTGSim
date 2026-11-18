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

/// An action other than passing that the player with priority can legally take now.
///
/// The engine lists an action only when every check passes: timing, costs, and,
/// once spells exist, at least one legal choice for each target. New kinds of
/// actions (casting a spell, activating an ability) become new variants here and
/// are built in `Game::legal_priority_actions`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PriorityAction {
    /// Play this land from the hand (rule 305.1).
    PlayLand { group_id: GroupId },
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
    /// The seat may take one of `actions` or pass. An empty list means passing is the
    /// only legal choice, which is what lets a client pass automatically.
    Priority {
        seat: usize,
        actions: Vec<PriorityAction>,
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
