//! Milestone 2 tests: Heuristic bot performance against random bot in mirror matches.

mod common;

use common::{balanced_deck, catalog_for, mirror_match, setup_test_environment};
use mtg_sim::bot::{HeuristicBot, RandomBot};

#[tokio::test(flavor = "multi_thread")]
async fn test_heuristic_beats_random_in_at_least_80_percent_of_200_mirror_games() {
    let ctx = setup_test_environment().await;
    let deck = balanced_deck(&ctx);
    let catalog = catalog_for(&ctx, &["synthetic-balanced"]);

    let start = std::time::Instant::now();
    let result = mirror_match(
        catalog,
        deck,
        200,
        10_000,
        || Box::new(HeuristicBot::new()),
        || Box::new(RandomBot::new()),
    );
    result.report("Heuristic vs Random mirror");
    println!("200 games in {:.1}s", start.elapsed().as_secs_f64());

    assert_eq!(result.total_games(), 200);
    assert_eq!(
        result.games[0], 100,
        "tested bot must sit in seat 0 half the time"
    );
    assert!(
        result.total_wins() >= 160,
        "Heuristic won {}/200 ({:.1}%), expected at least 80%",
        result.total_wins(),
        result.rate()
    );
}
