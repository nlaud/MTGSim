//! Server API request and response data types with TypeScript generation.

use mtg_cards::{FormatKey, UpdatePhase};
use mtg_core::{Decision, DecisionRequest, FormatConfig, FullView, ReplayFile, SeatView};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CreateGameRequest {
    pub deck_slugs: Vec<String>,
    /// Kept below 2^53 by the client, so JavaScript sends it exactly.
    #[ts(type = "number | null")]
    pub seed: Option<u64>,
    pub config: Option<FormatConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CreateGameResponse {
    pub game_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ReplayGameRequest {
    pub replay: ReplayFile,
    pub upto: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ServerMessage {
    FullView {
        view: FullView,
        decision_request: Option<DecisionRequest>,
    },
    SeatView {
        view: SeatView,
        decision_request: Option<DecisionRequest>,
    },
    Error {
        message: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
#[ts(export, rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ClientMessage {
    Decision { decision: Decision },
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct VersionResponse {
    pub engine_version: &'static str,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CardUpdateProgress {
    pub phase: UpdatePhase,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub file_index: usize,
    pub file_count: usize,
    pub current_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CardStatusResponse {
    pub state: String,
    pub card_data_date: Option<String>,
    pub last_check_time: Option<String>,
    pub progress: Option<CardUpdateProgress>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ValidateDeckRequest {
    pub text: String,
    pub format: FormatKey,
}

/// The Scryfall printing whose art shows a token, or `null` when no token card fits.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct TokenArtResponse {
    pub printing_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct LookupCardRequest {
    pub name: Option<String>,
    pub set: Option<String>,
    pub number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CreateDeckRequest {
    pub name: String,
    pub format: FormatKey,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SaveDeckRequest {
    pub name: Option<String>,
    pub format: FormatKey,
    pub text: String,
}
