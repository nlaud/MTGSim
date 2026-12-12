//! A four seat Commander batch: the format preset, commanders in the deck files, and bots that
//! play every request without a refused decision or an engine error (rule 903).

use crate::common;

use common::{TestContext, setup_test_environment};
use mtg_replay::PackReader;
use mtg_sim::bot::{HeuristicBot, RandomBot};
use mtg_sim::decks::{LoadedDeck, build_catalog_for_decks, load_deck};
use mtg_sim::runner::{BatchSpec, Entrant, EntrantSchedule, GameCaps, run_batch};
use std::process::Command;
use std::sync::Arc;

const SLUGS: [&str; 4] = [
    "synthetic-commander-1",
    "synthetic-commander-2",
    "synthetic-commander-3",
    "synthetic-commander-4",
];

fn write_commander_decks(ctx: &TestContext) {
    // The fourth invented deck needs a Background, which the engine does not support yet, so the
    // fourth seat plays the first deck again under its own name.
    let mut decks = fake_scryfall::four_invented_commander_decks();
    decks[3] = decks[0].clone();
    for (slug, text) in SLUGS.iter().zip(decks) {
        std::fs::write(ctx.data_dir.join("decks").join(format!("{slug}.txt")), text).unwrap();
    }
}

fn loaded(ctx: &TestContext) -> Vec<LoadedDeck> {
    SLUGS
        .iter()
        .map(|slug| load_deck(slug, &ctx.data_dir, &ctx.db).expect("load deck"))
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn commander_decks_load_with_their_commanders() {
    let ctx = setup_test_environment().await;
    write_commander_decks(&ctx);
    let decks = loaded(&ctx);
    assert_eq!(decks[0].commanders.len(), 1);
    assert_eq!(decks[1].commanders.len(), 2, "partner commanders");
    assert_eq!(decks[0].cards.len(), 99);
    assert_eq!(decks[1].cards.len(), 98);
    assert!(decks.iter().all(|d| d.companion.is_none()));
}

#[tokio::test(flavor = "multi_thread")]
async fn four_seat_commander_batch_has_no_refused_decisions_or_errors() {
    let ctx = setup_test_environment().await;
    write_commander_decks(&ctx);
    let decks = loaded(&ctx);
    let catalog = build_catalog_for_decks(&ctx.db, &decks).expect("catalog");
    let format = mtg_cards::FormatKey::Commander.format(4);
    assert_eq!(format.game.starting_life, mtg_core::Qty::from(40));

    let bot = |heuristic: bool| -> mtg_sim::runner::BotFactory {
        if heuristic {
            Arc::new(|| Box::new(HeuristicBot::new()))
        } else {
            Arc::new(|| Box::new(RandomBot::new()))
        }
    };
    let spec = BatchSpec {
        games: 12,
        run_seed: 77,
        threads: None,
        config: format.game,
        caps: GameCaps {
            max_turns: 30,
            max_decisions: 6000,
            ..GameCaps::default()
        },
        catalog,
        deck_table: decks.iter().map(|d| d.cards.clone()).collect(),
        commander_table: decks.iter().map(|d| d.commanders.clone()).collect(),
        companion_table: Vec::new(),
        entrants: EntrantSchedule::Fixed(vec![
            Entrant::new(0, bot(false), "random"),
            Entrant::new(1, bot(true), "heuristic"),
            Entrant::new(2, bot(false), "random"),
            Entrant::new(3, bot(true), "heuristic"),
        ]),
    };
    let mut records = Vec::new();
    run_batch(spec, |record| records.push(record));
    assert_eq!(records.len(), 12);
    for record in &records {
        assert_eq!(record.engine_error, None, "game {}", record.game);
        assert_eq!(record.seats.len(), 4);
        for seat in &record.seats {
            assert_eq!(
                seat.refused_decisions, 0,
                "game {} seat {}",
                record.game, seat.deck
            );
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn run_format_commander_plays_four_seats_and_keeps_the_commanders_in_replays() {
    let ctx = setup_test_environment().await;
    write_commander_decks(&ctx);
    let out = ctx._tmp.path().join("runs").join("commander");
    let cache = ctx.db.path().parent().unwrap().to_path_buf();
    let mut command = Command::new(env!("CARGO_BIN_EXE_mtg-sim"));
    command.args(["run", "--deck"]).args(SLUGS);
    command.args([
        "--bot",
        "random",
        "heuristic",
        "random",
        "heuristic",
        "--format",
        "commander",
        "--players",
        "4",
        "--games",
        "4",
        "--seed",
        "9",
        "--max-turns",
        "20",
        "--max-decisions",
        "4000",
        "--keep",
        "all",
        "--output",
        "json",
        "--out",
    ]);
    let result = command
        .arg(&out)
        .arg("--cache-dir")
        .arg(&cache)
        .arg("--data-dir")
        .arg(&ctx.data_dir)
        .output()
        .expect("run mtg-sim");
    assert!(
        result.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&result.stderr)
    );
    let summary: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out.join("summary.json")).unwrap()).unwrap();
    assert_eq!(summary["run"]["format"], "commander");
    assert_eq!(summary["run"]["players"], 4);
    assert_eq!(summary["stats"]["errors"]["count"], 0);

    let pack = PackReader::open(out.join("replays.mtgpack")).unwrap();
    assert_eq!(
        pack.header().format_config.starting_life,
        mtg_core::Qty::from(40)
    );
    assert!(pack.header().format_config.commander.is_some());
    assert_eq!(pack.header().commander_table.len(), 4);
    assert_eq!(pack.header().commander_table[1].len(), 2);
    let file = pack.game(0).expect("replay of game 0");
    assert_eq!(file.commanders.len(), 4);
}

#[tokio::test(flavor = "multi_thread")]
async fn run_refuses_a_deck_without_a_commander_in_commander() {
    let ctx = setup_test_environment().await;
    std::fs::write(
        ctx.data_dir
            .join("decks")
            .join("synthetic-no-commander.txt"),
        "Deck\n99 Synthetic Plains\n1 Synthetic Island\n",
    )
    .unwrap();
    let cache = ctx.db.path().parent().unwrap().to_path_buf();
    let result = Command::new(env!("CARGO_BIN_EXE_mtg-sim"))
        .args([
            "run",
            "--deck",
            "synthetic-no-commander",
            "--format",
            "commander",
            "--players",
            "4",
            "--games",
            "1",
            "--cache-dir",
        ])
        .arg(&cache)
        .arg("--data-dir")
        .arg(&ctx.data_dir)
        .output()
        .expect("run mtg-sim");
    assert!(!result.status.success());
    let stderr = String::from_utf8_lossy(&result.stderr);
    assert!(stderr.contains("not legal in Commander"), "{stderr}");
}
