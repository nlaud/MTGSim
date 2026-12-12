//! Stdio bots: an outside process plays seats through the line protocol.

use crate::common;

use common::{balanced_deck, catalog_for, setup_test_environment};
use mtg_core::FormatConfig;
use mtg_sim::bot::{Bot, HeuristicBot, RandomBot};
use mtg_sim::bots::ExternalBot;
use mtg_sim::runner::{GameCaps, GameRecord, play_game};

fn stdio_bot_command(kind: &str) -> String {
    format!(
        "\"{}\" stdio-bot --bot {kind}",
        env!("CARGO_BIN_EXE_mtg-sim")
    )
}

fn config(players: usize) -> FormatConfig {
    FormatConfig {
        player_count: players,
        ..FormatConfig::default()
    }
}

fn play(players: usize, bots: Vec<Box<dyn Bot>>, seed: u64) -> GameRecord {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let ctx = rt.block_on(setup_test_environment());
    let deck = balanced_deck(&ctx);
    let catalog = catalog_for(&ctx, &["synthetic-balanced"]);
    play_game(
        config(players),
        vec![deck; players],
        seed,
        bots,
        GameCaps {
            max_turns: 40,
            max_decisions: 6000,
            ..GameCaps::default()
        },
        catalog,
    )
}

#[test]
fn a_stdio_bot_plays_a_two_seat_game() {
    let external = ExternalBot::spawn(&stdio_bot_command("heuristic")).expect("spawn");
    let bots: Vec<Box<dyn Bot>> = vec![Box::new(external), Box::new(HeuristicBot::new())];
    let record = play(2, bots, 5);
    assert_eq!(record.engine_error, None);
    assert!(
        record.seats[0].bot.starts_with("stdio:"),
        "{:?}",
        record.seats
    );
    assert!(record.decisions > 20);
    // The line protocol keeps in step, so the process is not replaced by engine fallbacks.
    assert!(
        record.seats[0].refused_decisions * 4 < record.decisions,
        "{} of {} decisions refused",
        record.seats[0].refused_decisions,
        record.decisions
    );
    assert_eq!(record.seats[1].refused_decisions, 0);
}

#[test]
fn stdio_bots_play_a_three_seat_game() {
    let bots: Vec<Box<dyn Bot>> = vec![
        Box::new(ExternalBot::spawn(&stdio_bot_command("random")).expect("spawn")),
        Box::new(ExternalBot::spawn(&stdio_bot_command("heuristic")).expect("spawn")),
        Box::new(HeuristicBot::new()),
    ];
    let record = play(3, bots, 9);
    assert_eq!(record.engine_error, None);
    assert_eq!(record.seats.len(), 3);
    assert!(record.seats.iter().any(|s| s.placement == 1));
}

#[test]
fn a_crashing_stdio_bot_is_refused_and_the_game_goes_on() {
    // The process ends at once, so every decision of its seat is refused and replaced.
    let bots: Vec<Box<dyn Bot>> = vec![
        Box::new(ExternalBot::spawn("exit 0").expect("spawn")),
        Box::new(RandomBot::new()),
    ];
    let record = play(2, bots, 3);
    assert_eq!(record.engine_error, None);
    assert!(record.seats[0].refused_decisions > 0);
    assert_eq!(record.seats[0].bot, "stdio:exit 0");
}

#[test]
fn a_stdio_bot_that_sends_garbage_is_refused() {
    let command = if cfg!(windows) {
        "echo not json"
    } else {
        "while read line; do echo not json; done"
    };
    let bots: Vec<Box<dyn Bot>> = vec![
        Box::new(ExternalBot::spawn(command).expect("spawn")),
        Box::new(RandomBot::new()),
    ];
    let record = play(2, bots, 4);
    assert_eq!(record.engine_error, None);
    assert!(record.seats[0].refused_decisions > 0);
}
