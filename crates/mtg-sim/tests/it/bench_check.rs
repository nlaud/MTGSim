//! The invented workload and the `bench-check` budget gate.

use mtg_sim::workload::{Workload, WorkloadBot};
use std::process::Command;

fn budget_file(dir: &std::path::Path, min: f64) -> std::path::PathBuf {
    let path = dir.join("budget.json");
    std::fs::write(
        &path,
        format!(r#"{{"workload":"test","games":3,"threads":1,"min_games_per_second":{min}}}"#),
    )
    .unwrap();
    path
}

#[test]
fn workload_plays_games_for_both_bots() {
    let workload = Workload::new().expect("workload");
    assert_eq!(workload.deck.len(), 40);
    for bot in [WorkloadBot::Random, WorkloadBot::Heuristic] {
        workload.play(3, 1, bot, 2);
    }
    let game = workload.mid_game(7);
    assert!(game.turn_number >= 5);
}

#[test]
fn bench_check_passes_and_fails_on_the_budget() {
    let dir = tempfile::tempdir().unwrap();
    let run = |min: f64| {
        Command::new(env!("CARGO_BIN_EXE_mtg-sim"))
            .arg("bench-check")
            .arg("--budget")
            .arg(budget_file(dir.path(), min))
            .output()
            .unwrap()
    };
    let pass = run(0.0001);
    assert!(pass.status.success());
    assert!(String::from_utf8_lossy(&pass.stdout).contains("games/s"));
    let fail = run(1e9);
    assert!(!fail.status.success());
    assert!(String::from_utf8_lossy(&fail.stderr).contains("below the budget"));
}

#[test]
fn tracked_budget_file_is_valid() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("perf-budget.json");
    let budget: serde_json::Value = serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
    assert!(budget["min_games_per_second"].as_f64().unwrap() > 0.0);
    assert!(budget["games"].as_u64().unwrap() > 0);
}
