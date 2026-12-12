//! End to end tests of the `mtg-sim` binary against a fake-scryfall database and invented decks.

use crate::common;

use common::{TestContext, balanced_deck, setup_test_environment};
use mtg_replay::PackReader;
use std::path::Path;
use std::process::{Command, Output};

fn write_decks(ctx: &TestContext) {
    balanced_deck(ctx);
    let decks = ctx.data_dir.join("decks");
    std::fs::write(
        decks.join("synthetic-green.txt"),
        "Deck\n20 Synthetic Forest\n20 Synthetic Trampler\n",
    )
    .unwrap();
    std::fs::write(
        decks.join("synthetic-red.txt"),
        "Deck\n20 Synthetic Mountain\n10 Synthetic Goblin\n10 Synthetic Bolt\n",
    )
    .unwrap();
}

fn cache_dir(ctx: &TestContext) -> std::path::PathBuf {
    ctx.db.path().parent().unwrap().to_path_buf()
}

fn sim(ctx: &TestContext, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_mtg-sim"))
        .args(args)
        .arg("--cache-dir")
        .arg(cache_dir(ctx))
        .arg("--data-dir")
        .arg(&ctx.data_dir)
        .output()
        .expect("run mtg-sim")
}

fn text(out: &[u8]) -> String {
    String::from_utf8_lossy(out).into_owned()
}

fn read_json(path: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn two_seat_run_writes_every_output_file() {
    let ctx = setup_test_environment().await;
    write_decks(&ctx);
    let out = ctx._tmp.path().join("runs").join("two");
    let result = sim(
        &ctx,
        &[
            "run",
            "--deck",
            "synthetic-balanced",
            "synthetic-green",
            "--bot",
            "random",
            "--games",
            "24",
            "--seed",
            "5",
            "--max-turns",
            "15",
            "--max-decisions",
            "2000",
            "--out",
            out.to_str().unwrap(),
            "--output",
            "json",
            "--keep",
            "all",
        ],
    );
    assert!(result.status.success(), "stderr: {}", text(&result.stderr));
    assert!(text(&result.stderr).contains("games 24/24"));

    // stdout is the summary.
    let stdout: serde_json::Value = serde_json::from_slice(&result.stdout).expect("json stdout");
    assert_eq!(stdout["run"]["games"], 24);
    assert_eq!(stdout["stats"]["decks"].as_array().unwrap().len(), 2);

    let summary = read_json(&out.join("summary.json"));
    assert_eq!(summary["run"], stdout["run"]);
    assert_eq!(summary["stats"], stdout["stats"]);
    assert_eq!(summary["run"]["kept_games"], 24);
    let deck0 = &summary["stats"]["decks"][0];
    assert_eq!(deck0["deck"], "synthetic-balanced");
    assert_eq!(deck0["games"], 24);
    assert_eq!(deck0["count"], 24);
    assert_eq!(deck0["game_ranges"], "0-23");
    assert_eq!(deck0["first_kept_game"], 0);
    assert_eq!(
        deck0["link"],
        "http://127.0.0.1:7878/replays?run=two&game=0"
    );

    let decks_csv = std::fs::read_to_string(out.join("decks.csv")).unwrap();
    assert_eq!(decks_csv.lines().count(), 3);
    assert!(decks_csv.starts_with("deck,bot,games,wins"));
    let matchups = std::fs::read_to_string(out.join("matchups.csv")).unwrap();
    assert_eq!(matchups.lines().count(), 2);
    let games = std::fs::read_to_string(out.join("games.csv")).unwrap();
    let lines: Vec<&str> = games.lines().collect();
    assert_eq!(lines.len(), 25);
    assert!(lines[1].starts_with("0,"));
    // A game without an engine error has an empty error message after its link.
    assert!(lines[0].ends_with(",link,error_message"));
    assert!(lines[1].ends_with("http://127.0.0.1:7878/replays?run=two&game=0,"));

    let pack = PackReader::open(out.join("replays.mtgpack")).unwrap();
    assert_eq!(pack.index().len(), 24);
    assert_eq!(pack.header().deck_table.len(), 2);
    // The replays name the decks as their files do: by the name inside a deck file, else by
    // the file name.
    assert_eq!(
        pack.header().deck_names,
        vec!["Synthetic Balanced", "synthetic-green"]
    );

    // Same seed gives the same statistics.
    let again = ctx._tmp.path().join("runs").join("again");
    let second = sim(
        &ctx,
        &[
            "run",
            "--deck",
            "synthetic-balanced",
            "synthetic-green",
            "--bot",
            "random",
            "--games",
            "24",
            "--seed",
            "5",
            "--threads",
            "1",
            "--max-turns",
            "15",
            "--max-decisions",
            "2000",
            "--out",
            again.to_str().unwrap(),
        ],
    );
    assert!(second.status.success());
    assert_eq!(
        std::fs::read(out.join("replays.mtgpack")).unwrap(),
        std::fs::read(again.join("replays.mtgpack")).unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(out.join("games.csv"))
            .unwrap()
            .replace("run=two", "run=again"),
        std::fs::read_to_string(again.join("games.csv")).unwrap()
    );

    // Replay export: both formats.
    let mtgr = ctx._tmp.path().join("g3.mtgr");
    let json = ctx._tmp.path().join("g3.json");
    for target in [&mtgr, &json] {
        let export = Command::new(env!("CARGO_BIN_EXE_mtg-sim"))
            .args(["replay", "export", "--game", "3", "--run"])
            .arg(&out)
            .arg("--out")
            .arg(target)
            .output()
            .unwrap();
        assert!(export.status.success(), "{}", text(&export.stderr));
    }
    let from_pack = pack.game(3).unwrap();
    let from_json: mtg_core::ReplayFile =
        serde_json::from_slice(&std::fs::read(&json).unwrap()).unwrap();
    assert_eq!(from_json, from_pack);
    let from_mtgr = mtg_replay::decode_replay(&std::fs::read(&mtgr).unwrap()).unwrap();
    assert_eq!(from_mtgr, from_pack);
}

#[tokio::test(flavor = "multi_thread")]
async fn three_seat_pool_run_has_matchup_matrix_and_keep_filter() {
    let ctx = setup_test_environment().await;
    write_decks(&ctx);
    let out = ctx._tmp.path().join("three");
    let result = sim(
        &ctx,
        &[
            "run",
            "--deck",
            "synthetic-balanced",
            "synthetic-green",
            "synthetic-red",
            "--players",
            "3",
            "--bot",
            "random",
            "heuristic",
            "random",
            "--games",
            "18",
            "--max-turns",
            "12",
            "--max-decisions",
            "2000",
            "--keep",
            "sample:5",
            "--out",
            out.to_str().unwrap(),
            "--output",
            "table",
        ],
    );
    assert!(result.status.success(), "stderr: {}", text(&result.stderr));
    let table = text(&result.stdout);
    assert!(table.contains("matchup matrix"), "{table}");
    assert!(table.contains("position 3"), "{table}");

    let summary = read_json(&out.join("summary.json"));
    assert_eq!(summary["run"]["players"], 3);
    assert_eq!(summary["run"]["kept_games"], 5);
    let stats = &summary["stats"];
    assert_eq!(stats["decks"].as_array().unwrap().len(), 3);
    assert_eq!(stats["turn_order"].as_array().unwrap().len(), 3);
    assert_eq!(stats["matrix"]["labels"].as_array().unwrap().len(), 3);
    assert_eq!(stats["matchups"].as_array().unwrap().len(), 3);
    for d in stats["decks"].as_array().unwrap() {
        assert_eq!(d["games"], 18);
        assert_eq!(d["placement_counts"].as_array().unwrap().len(), 3);
    }

    let pack = PackReader::open(out.join("replays.mtgpack")).unwrap();
    assert_eq!(pack.index().len(), 5);
    for meta in pack.index() {
        assert_eq!(meta.decks.len(), 3);
    }
    let games = std::fs::read_to_string(out.join("games.csv")).unwrap();
    let linked = games
        .lines()
        .skip(1)
        .filter(|l| l.contains("/replays?run=three&game="))
        .count();
    assert_eq!(linked, 5);

    // A filter that matches nothing keeps nothing.
    let none = ctx._tmp.path().join("none");
    let result = sim(
        &ctx,
        &[
            "run",
            "--deck",
            "synthetic-balanced",
            "synthetic-green",
            "--bot",
            "random",
            "--games",
            "6",
            "--keep",
            "filter:seats=3",
            "--out",
            none.to_str().unwrap(),
            "--output",
            "csv",
            "--max-turns",
            "10",
        ],
    );
    assert!(result.status.success(), "{}", text(&result.stderr));
    assert!(text(&result.stdout).starts_with("deck,bot,games"));
    assert_eq!(
        PackReader::open(none.join("replays.mtgpack"))
            .unwrap()
            .index()
            .len(),
        0
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_input_is_reported() {
    let ctx = setup_test_environment().await;
    write_decks(&ctx);
    for args in [
        vec!["run", "--deck", "missing-deck"],
        vec!["run", "--deck", "synthetic-green", "--players", "9"],
        vec![
            "run",
            "--deck",
            "synthetic-green",
            "--format",
            "commander",
            "--players",
            "7",
        ],
        vec!["run", "--deck", "synthetic-green", "--bot", "magic"],
        vec!["run", "--deck", "synthetic-green", "--format", "nope"],
        vec!["run", "--deck", "synthetic-green", "--keep", "all"],
        vec![
            "run",
            "--deck",
            "synthetic-green",
            "synthetic-red",
            "synthetic-balanced",
            "--bot",
            "random",
            "random",
        ],
    ] {
        let result = sim(&ctx, &args);
        assert!(!result.status.success(), "{args:?} should fail");
        assert!(text(&result.stderr).contains("error:"), "{args:?}");
    }
    // The invented cards are not legal in a real format.
    let result = sim(
        &ctx,
        &["run", "--deck", "synthetic-green", "--format", "standard"],
    );
    assert!(!result.status.success());
    assert!(
        text(&result.stderr).contains("not legal"),
        "{}",
        text(&result.stderr)
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stdio_bot_plays_in_a_run() {
    let ctx = setup_test_environment().await;
    write_decks(&ctx);
    let out = ctx._tmp.path().join("runs").join("stdio");
    let command = format!(
        "stdio:\"{}\" stdio-bot --bot random",
        env!("CARGO_BIN_EXE_mtg-sim")
    );
    let result = sim(
        &ctx,
        &[
            "run",
            "--deck",
            "synthetic-balanced",
            "--bot",
            &command,
            "heuristic",
            "--games",
            "4",
            "--seed",
            "3",
            "--max-turns",
            "10",
            "--max-decisions",
            "1500",
            "--out",
            out.to_str().unwrap(),
            "--output",
            "json",
        ],
    );
    assert!(result.status.success(), "{}", text(&result.stderr));

    let summary = read_json(&out.join("summary.json"));
    assert_eq!(summary["stats"]["games"], 4);
    assert_eq!(summary["stats"]["errors"]["count"], 0);
    let bots: Vec<&str> = summary["run"]["bots"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b.as_str().unwrap())
        .collect();
    assert!(bots.iter().any(|b| b.starts_with("stdio:")), "{bots:?}");
    assert!(bots.contains(&"heuristic"), "{bots:?}");

    // The stdio process answered, so the games have real decisions from both seats.
    let games = std::fs::read_to_string(out.join("games.csv")).unwrap();
    assert_eq!(games.lines().count(), 5);

    // A command that cannot be given at all, or a missing command, is reported.
    let result = sim(
        &ctx,
        &["run", "--deck", "synthetic-balanced", "--bot", "stdio:"],
    );
    assert!(!result.status.success());
    assert!(text(&result.stderr).contains("stdio bot needs a command"));
}
