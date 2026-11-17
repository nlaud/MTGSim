use crate::catalog::CardCatalog;
use crate::decision::{Decision, DecisionError};
use crate::game::Game;
use crate::qty::Qty;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// Game format configuration.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct FormatConfig {
    pub starting_life: Qty,
    pub starting_hand_size: usize,
    pub max_hand_size: usize,
    pub player_count: usize,
}

impl Default for FormatConfig {
    fn default() -> Self {
        Self {
            starting_life: Qty::from(20),
            starting_hand_size: 7,
            max_hand_size: 7,
            player_count: 2,
        }
    }
}

/// A complete replay file capable of exactly reproducing a game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ReplayFile {
    pub format_version: u32,
    pub engine_version: String,
    pub config: FormatConfig,
    pub decks: Vec<Vec<String>>,
    /// Seeds are kept below 2^53 by the server so JavaScript reads them exactly.
    #[ts(type = "number")]
    pub seed: u64,
    pub decisions: Vec<Decision>,
}

/// Rebuilds a game from a replay file, stopping after `upto` decisions if provided.
pub fn replay(
    file: &ReplayFile,
    catalog: Arc<dyn CardCatalog>,
    upto: Option<usize>,
) -> Result<Game, DecisionError> {
    if file.format_version != 1 {
        return Err(DecisionError::InvalidDecision(format!(
            "Unsupported replay format version {}",
            file.format_version
        )));
    }
    let mut game = Game::new(file.config.clone(), file.decks.clone(), file.seed, catalog)?;

    let limit = upto
        .unwrap_or(file.decisions.len())
        .min(file.decisions.len());
    for decision in &file.decisions[..limit] {
        game.advance();
        game.submit(decision.clone())?;
    }
    game.advance();
    Ok(game)
}
