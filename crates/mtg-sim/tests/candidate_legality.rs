//! Candidates built without checking each one must still be legal, and the lazy context must
//! give a bot the same view and candidates as the eager one.

use mtg_core::decision::DecisionRequest;
use mtg_core::game::Game;
use mtg_core::replay::FormatConfig;
use mtg_core::rng::Rng;
use mtg_sim::bot::{BotContext, candidate_decisions, is_legal};
use mtg_sim::workload::Workload;

#[test]
fn every_candidate_is_legal_in_2_and_3_seat_games() {
    let workload = Workload::new().expect("workload");
    for players in [2usize, 3] {
        let mut checked = 0u64;
        for seed in 0..6u64 {
            let mut game = Game::new(
                FormatConfig {
                    player_count: players,
                    ..FormatConfig::default()
                },
                mtg_core::SeatDeck::from_mains(vec![workload.deck.clone(); players]),
                seed + 1,
                workload.catalog.clone(),
            )
            .expect("game");
            let mut rng = Rng::seed_from_u64(seed);
            for _ in 0..4000 {
                let request = game.advance();
                if matches!(request, DecisionRequest::GameOver(_)) {
                    break;
                }
                let candidates = candidate_decisions(&game);
                assert!(!candidates.is_empty(), "no candidates for {request:?}");
                for c in &candidates {
                    assert!(
                        is_legal(&game, c),
                        "illegal candidate {c:?} for {request:?}"
                    );
                    checked += 1;
                }
                let pick = rng.next_bounded(candidates.len() as u64) as usize;
                game.submit(candidates[pick].clone()).expect("submit");
            }
        }
        assert!(checked > 1000, "only {checked} candidates checked");
    }
}

#[test]
fn lazy_context_matches_the_eager_one() {
    let workload = Workload::new().expect("workload");
    let mut game = workload.mid_game(11);
    let request = game.advance();
    let seat = request.seat().expect("seat");
    let view = game.seat_view(seat);
    let candidates = candidate_decisions(&game);
    let mut rng_a = Rng::seed_from_u64(1);
    let mut rng_b = Rng::seed_from_u64(1);
    let eager = BotContext::new(seat, &view, &request, &mut rng_a, &candidates, &game);
    let lazy = BotContext::lazy(seat, &request, &mut rng_b, &game);
    assert_eq!(eager.candidate_decisions(), lazy.candidate_decisions());
    assert_eq!(
        serde_json::to_string(eager.view()).unwrap(),
        serde_json::to_string(lazy.view()).unwrap()
    );
}
