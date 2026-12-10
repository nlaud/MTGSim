//! The language-neutral JSON protocol between a game host and its clients.
//!
//! The same messages travel over WebSocket (the browser and outside bots) and over stdio
//! (one JSON message a line, in both directions).
//! See `docs/bot-protocol.md`.

use crate::decision::{Decision, DecisionRequest};
use crate::view::{FullView, SeatView};
use serde::{Deserialize, Serialize};

/// The protocol version carried by `hello`.
pub const PROTOCOL_VERSION: u32 = 1;

/// A message from the host to a client.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ServerMessage {
    /// Sent first on every connection.
    /// `seat` is `null` for a full information viewer.
    Hello {
        protocol_version: u32,
        seat: Option<usize>,
        player_count: usize,
    },
    FullView {
        view: FullView,
        decision_request: Option<DecisionRequest>,
    },
    SeatView {
        view: SeatView,
        decision_request: Option<DecisionRequest>,
    },
    /// Sent once after the final view when the game has ended.
    /// `placements` has one entry per seat; 1 is the winner and seats that share a place share a number.
    GameOver {
        placements: Vec<u8>,
        reason: String,
    },
    Error {
        message: String,
    },
}

/// A message from a client to the host.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ClientMessage {
    /// `answers` is the `decisionIndex` of the view the client decided on. When a decision that
    /// answered a request came after that view, the request it answers is gone and the host
    /// drops the decision without an error. Sandbox commands, loop recording and concessions in
    /// between do not change the request. A client that leaves it out answers whatever request
    /// is pending.
    Decision {
        decision: Decision,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        #[ts(optional)]
        answers: Option<usize>,
    },
}

impl ServerMessage {
    /// The hello for a seat client, or a full information viewer when `seat` is `None`.
    pub fn hello(seat: Option<usize>, player_count: usize) -> Self {
        Self::Hello {
            protocol_version: PROTOCOL_VERSION,
            seat,
            player_count,
        }
    }
}
