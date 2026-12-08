use crate::catalog::CardCatalog;
use crate::decision::{Decision, DecisionError};
use crate::game::Game;
use crate::qty::Qty;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// When a player's first mulligan is free: it does not count toward the cards they put on the
/// bottom of their library (rules 103.5c and 903.12g).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub enum FreeMulligan {
    /// Every mulligan counts.
    Never,
    /// The first mulligan is free in a game with more than two players (rule 103.5c).
    #[default]
    Multiplayer,
    /// The first mulligan is always free, as in Brawl (rule 903.12g).
    Always,
}

/// The rules of the Commander variant that change how the game is played (rule 903).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CommanderRules {
    /// The extra generic mana a commander costs for each earlier cast from the command zone
    /// (rule 903.8).
    pub tax_per_cast: Qty,
    /// The combat damage from one commander that makes a player lose (rules 903.10a and
    /// 704.6c), or none when the variant does not use that rule, as in Brawl (rule 903.12h).
    pub damage_to_lose: Option<Qty>,
}

impl Default for CommanderRules {
    fn default() -> Self {
        Self {
            tax_per_cast: Qty::from(2),
            damage_to_lose: Some(Qty::from(21)),
        }
    }
}

fn attack_multiple_players_default() -> bool {
    true
}

/// Game format configuration: the rules a game is played with.
///
/// Every field added after the first replay format has a serde default, so older replay files
/// and run packs still load.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct FormatConfig {
    pub starting_life: Qty,
    pub starting_hand_size: usize,
    pub max_hand_size: usize,
    pub player_count: usize,
    /// When the first mulligan is free (rules 103.5c and 903.12g).
    #[serde(default)]
    pub free_mulligan: FreeMulligan,
    /// Whether the active player may attack more than one player in a combat (rule 802).
    #[serde(default = "attack_multiple_players_default")]
    pub attack_multiple_players: bool,
    /// The Commander rules, when the game uses that variant (rule 903).
    #[serde(default)]
    pub commander: Option<CommanderRules>,
    /// Whether seats are shuffled randomly around the table when the game begins (rule 806.3).
    #[serde(default)]
    pub random_seating: bool,
}

impl Default for FormatConfig {
    fn default() -> Self {
        Self {
            starting_life: Qty::from(20),
            starting_hand_size: 7,
            max_hand_size: 7,
            player_count: 2,
            free_mulligan: FreeMulligan::Multiplayer,
            attack_multiple_players: true,
            commander: None,
            random_seating: false,
        }
    }
}

impl FormatConfig {
    /// The starting life total that a named format gives each player (rule 103.4).
    pub fn starting_life_for(format: &str, player_count: usize) -> Option<i64> {
        match format {
            "commander" => Some(40),
            "brawl" => Some(if player_count > 2 { 30 } else { 25 }),
            "standard" | "pioneer" | "modern" | "legacy" | "vintage" | "pauper" => Some(20),
            _ => None,
        }
    }
}

/// What one seat brings to a game: its main deck, its commanders and its companion.
///
/// Commanders start in the command zone (rule 903.6) and the companion starts outside the game
/// (rule 702.139a). Neither is part of the main deck.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct SeatDeck {
    pub main: Vec<String>,
    #[serde(default)]
    pub commanders: Vec<String>,
    /// Pre-game color choices for commanders whose static ability calls for one, indexed to match
    /// `commanders` (rule 903.4b).
    #[serde(default)]
    pub commander_colors: Vec<Option<mtg_ir::mana::Color>>,
    #[serde(default)]
    pub companion: Option<String>,
    /// The cards the seat has outside the game: its sideboard (rule 108.3b) and its dungeon
    /// cards (rule 309.2a).
    #[serde(default)]
    pub sideboard: Vec<String>,
    /// The stickers the player has access to, as text such as "name Dark" (rule 123.2c).
    #[serde(default)]
    pub stickers: Vec<String>,
    /// The colors circled for a card as letters, such as "WB" (rule 207.5).
    #[serde(default)]
    pub circled: Vec<(String, String)>,
}

impl SeatDeck {
    /// A seat with only a main deck.
    pub fn new(main: Vec<String>) -> Self {
        Self {
            main,
            commanders: Vec::new(),
            commander_colors: Vec::new(),
            companion: None,
            sideboard: Vec::new(),
            stickers: Vec::new(),
            circled: Vec::new(),
        }
    }

    /// One seat per main deck, none with commanders or a companion.
    pub fn from_mains(mains: Vec<Vec<String>>) -> Vec<SeatDeck> {
        mains.into_iter().map(SeatDeck::new).collect()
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
    /// The commanders of each seat, empty for older files (rule 903.6).
    #[serde(default)]
    pub commanders: Vec<Vec<String>>,
    /// The companion of each seat, empty for older files (rule 702.139a).
    #[serde(default)]
    pub companions: Vec<Option<String>>,
    /// The sideboard of each seat, empty for older files (rule 108.3b).
    #[serde(default)]
    pub sideboards: Vec<Vec<String>>,
    /// The stickers of each seat, empty for older files (rule 123.2c).
    #[serde(default)]
    pub stickers: Vec<Vec<String>>,
    /// The colors circled by each seat, empty for older files (rule 207.5).
    #[serde(default)]
    pub circles: Vec<Vec<(String, String)>>,
    /// The color each seat chose for each of its commanders, empty for older files
    /// (rule 903.4b).
    #[serde(default)]
    pub commander_colors: Vec<Vec<Option<mtg_ir::mana::Color>>>,
    /// Seeds are kept below 2^53 by the server so JavaScript reads them exactly.
    #[ts(type = "number")]
    pub seed: u64,
    pub decisions: Vec<Decision>,
}

impl ReplayFile {
    /// The seats of this file, with no commanders or companion for files that predate them.
    pub fn seat_decks(&self) -> Vec<SeatDeck> {
        self.decks
            .iter()
            .enumerate()
            .map(|(seat, main)| SeatDeck {
                main: main.clone(),
                commanders: self.commanders.get(seat).cloned().unwrap_or_default(),
                commander_colors: self.commander_colors.get(seat).cloned().unwrap_or_default(),
                companion: self.companions.get(seat).cloned().flatten(),
                sideboard: self.sideboards.get(seat).cloned().unwrap_or_default(),
                stickers: self.stickers.get(seat).cloned().unwrap_or_default(),
                circled: self.circles.get(seat).cloned().unwrap_or_default(),
            })
            .collect()
    }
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
    let mut game = Game::new(file.config.clone(), file.seat_decks(), file.seed, catalog)?;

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
