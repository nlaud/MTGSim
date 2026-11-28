//! MTGSim: Headless simulator, bot API, and batch game runner.

pub mod bot;
pub mod bots;
pub mod cli;
pub mod decks;
pub mod keep;
pub mod output;
pub mod run;
pub mod runner;
pub mod stats;
pub mod stdio_bot;
pub mod workload;

pub use bot::{
    Bot, BotContext, HeuristicBot, RandomBot, SearchBot, all_legal_decisions, candidate_decisions,
    is_legal,
};
pub use bots::ExternalBot;
pub use decks::{LoadedDeck, build_catalog, build_catalog_for_decks, load_deck};
pub use runner::{
    BatchSpec, BotFactory, Entrant, EntrantSchedule, GameCaps, GameOptions, GameRecord, SeatRecord,
    build_entrant_schedule, calculate_placements, play_game, play_game_with_options, run_batch,
    run_batch_until, splitmix64,
};
