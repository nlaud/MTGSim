//! Server API request and response data types with TypeScript generation.

use mtg_cards::{FormatKey, UpdatePhase};
pub use mtg_core::protocol::{ClientMessage, ServerMessage};
use mtg_core::{FormatConfig, ReplayFile};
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
    /// The format to play. Without a config, the server builds the game rules from the format
    /// (or from the decks, when they all share a format) and the number of seats.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub format: Option<FormatKey>,
    /// One entry per seat: `null` for a human or outside client, or a built-in bot name
    /// (`random`, `heuristic`, `search`) that the server plays itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub bots: Option<Vec<Option<String>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CreateGameResponse {
    pub game_id: String,
    /// The format whose rules the game uses.
    pub format: FormatKey,
    /// Why the game uses these rules, when the choice was not obvious.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ReplayGameRequest {
    pub replay: ReplayFile,
    pub upto: Option<usize>,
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
