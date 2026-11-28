mod common;

use common::{TestContext, balanced_deck, catalog_for, setup_test_environment};
use mtg_cards::FormatKey;
use mtg_core::FormatConfig;
use mtg_core::catalog::CardCatalog;
use mtg_core::decision::DecisionRequest;
use mtg_core::game::Game;
use mtg_core::rng::Rng;
use mtg_sim::bot::{Bot, BotContext, candidate_decisions};
use mtg_sim::bots::heuristic::HeuristicBot;
use mtg_sim::bots::search::SearchBot;
use mtg_sim::decks::{build_catalog_for_decks, load_deck};
use std::sync::Arc;

fn create_sample_decks(ctx: &TestContext) {
    let green_txt = "Deck\n20 Synthetic Forest\n20 Synthetic Trampler\n";
    std::fs::write(
        ctx.data_dir.join("decks").join("synthetic-green.txt"),
        green_txt,
    )
    .expect("write green deck");

    let red_deck = mtg_cards::deck_store::DeckMetadata {
        name: "Synthetic Red".to_string(),
        format: FormatKey::Freeform,
        cards: vec![
            mtg_cards::deck_store::ResolvedCardRef {
                name: "Synthetic Mountain".to_string(),
                oracle_id: None,
                printing_id: None,
                quantity: 20,
                section: mtg_cards::decklist::DeckSection::Deck,
            },
            mtg_cards::deck_store::ResolvedCardRef {
                name: "Synthetic Goblin".to_string(),
                oracle_id: None,
                printing_id: None,
                quantity: 10,
                section: mtg_cards::decklist::DeckSection::Deck,
            },
            mtg_cards::deck_store::ResolvedCardRef {
                name: "Synthetic Bolt".to_string(),
                oracle_id: None,
                printing_id: None,
                quantity: 10,
                section: mtg_cards::decklist::DeckSection::Deck,
            },
        ],
    };
    let json_bytes = serde_json::to_vec_pretty(&red_deck).expect("serialize");
    std::fs::write(
        ctx.data_dir.join("decks").join("synthetic-red.json"),
        json_bytes,
    )
    .expect("write red deck");
}

async fn run_hidden_info_determinization_check(
    player_count: usize,
    decks: Vec<Vec<String>>,
    seed: u64,
    catalog: Arc<dyn CardCatalog>,
    target_states: usize,
) {
    let config = FormatConfig {
        starting_life: mtg_core::qty::Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count,
    };

    let mut game = Game::new(config, decks, seed, catalog).expect("create game");
    let mut heuristic_bots: Vec<HeuristicBot> =
        (0..player_count).map(|_| HeuristicBot::new()).collect();
    let mut game_bot_rng = Rng::seed_from_u64(seed ^ 0x12345678);

    let mut tested_states = 0;
    let mut redeal_seed = 999_999;

    while game.turn_number <= 30 && tested_states < target_states {
        let req = game.advance();
        if let DecisionRequest::GameOver(_) = req {
            break;
        }

        let seat = match req.seat() {
            Some(s) => s,
            None => break,
        };

        let candidates = candidate_decisions(&game);
        if candidates.is_empty() {
            break;
        }

        // We want a real pending Priority request with at least 3 candidates after several turns
        if matches!(req, DecisionRequest::Priority { .. })
            && candidates.len() >= 3
            && game.turn_number >= 2
        {
            let mut game2 = None;
            for attempt in 0..50 {
                let mut redeal_rng = Rng::seed_from_u64(redeal_seed + attempt as u64 * 31);
                let cand_game2 = game.determinize(seat, &mut redeal_rng);

                let opponents: Vec<usize> = (0..player_count).filter(|&s| s != seat).collect();
                let hands_differ = opponents.iter().any(|&opp| {
                    let h1: Vec<_> = game.players[opp]
                        .hand
                        .groups
                        .iter()
                        .map(|g| (g.state.kind.clone(), g.qty.clone()))
                        .collect();
                    let h2: Vec<_> = cand_game2.players[opp]
                        .hand
                        .groups
                        .iter()
                        .map(|g| (g.state.kind.clone(), g.qty.clone()))
                        .collect();
                    h1 != h2
                });

                if hands_differ {
                    game2 = Some(cand_game2);
                    break;
                }
            }
            redeal_seed += 1000;
            let game2 = game2.expect("Determinization must produce differing opponent hands");

            // 1. Assert deciding seat's seat_view is equal in both
            assert_eq!(
                game.seat_view(seat),
                game2.seat_view(seat),
                "Deciding seat {seat} must have identical seat_view in both games"
            );

            // 2. Assert that opponents' hands actually differ
            let opponents: Vec<usize> = (0..player_count).filter(|&s| s != seat).collect();
            let mut hands_differ = false;
            for &opp in &opponents {
                let hand1: Vec<_> = game.players[opp]
                    .hand
                    .groups
                    .iter()
                    .map(|g| (g.state.kind.clone(), g.qty.clone()))
                    .collect();
                let hand2: Vec<_> = game2.players[opp]
                    .hand
                    .groups
                    .iter()
                    .map(|g| (g.state.kind.clone(), g.qty.clone()))
                    .collect();
                if hand1 != hand2 {
                    hands_differ = true;
                    break;
                }
            }
            assert!(
                hands_differ,
                "Opponents' hands must actually differ after determinization"
            );

            // 3. Assert SearchBot with the same seed returns the same decision for both
            let candidates2 = candidate_decisions(&game2);
            assert_eq!(candidates, candidates2);

            let view1 = game.seat_view(seat);
            let view2 = game2.seat_view(seat);

            let mut bot_rng1 = Rng::seed_from_u64(777_777 + tested_states as u64);
            let mut bot_rng2 = Rng::seed_from_u64(777_777 + tested_states as u64);

            let mut ctx1 = BotContext::new(seat, &view1, &req, &mut bot_rng1, &candidates, &game);
            let mut bot1 = SearchBot::new();
            let choice1 = bot1.decide(&mut ctx1);

            let mut ctx2 = BotContext::new(seat, &view2, &req, &mut bot_rng2, &candidates2, &game2);
            let mut bot2 = SearchBot::new();
            let choice2 = bot2.decide(&mut ctx2);

            assert_eq!(
                choice1,
                choice2,
                "SearchBot must make identical choice for identical views across differing hidden states (turn {}, seat {}, candidates {})",
                game.turn_number,
                seat,
                candidates.len()
            );

            tested_states += 1;
        }

        // Submit decision to advance the game
        let view = game.seat_view(seat);
        let mut ctx = BotContext::new(seat, &view, &req, &mut game_bot_rng, &candidates, &game);
        let choice = heuristic_bots[seat].decide(&mut ctx);
        if game.submit(choice).is_err() {
            break;
        }
    }

    assert!(
        tested_states >= target_states,
        "Expected to test at least {target_states} states in {player_count}-player game, but tested {tested_states}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_search_bot_identical_choice_for_identical_views_with_same_seed() {
    let ctx = setup_test_environment().await;
    create_sample_decks(&ctx);

    let green = load_deck("synthetic-green", &ctx.data_dir, &ctx.db).expect("green");
    let red = load_deck("synthetic-red", &ctx.data_dir, &ctx.db).expect("red");
    let catalog = build_catalog_for_decks(&ctx.db, &[green.clone(), red.clone()]).expect("catalog");

    // 1. Test across several states in a 2-seat game
    run_hidden_info_determinization_check(
        2,
        vec![green.cards.clone(), red.cards.clone()],
        12345,
        catalog.clone(),
        3,
    )
    .await;

    // 2. Test in a 3-seat game
    run_hidden_info_determinization_check(
        3,
        vec![green.cards.clone(), red.cards.clone(), green.cards.clone()],
        54321,
        catalog,
        1,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn test_measure_search_bot_decision_time() {
    let ctx = setup_test_environment().await;
    create_sample_decks(&ctx);

    let green = load_deck("synthetic-green", &ctx.data_dir, &ctx.db).expect("green");
    let red = load_deck("synthetic-red", &ctx.data_dir, &ctx.db).expect("red");
    let catalog = build_catalog_for_decks(&ctx.db, &[green.clone(), red.clone()]).expect("catalog");

    let config = FormatConfig {
        starting_life: mtg_core::qty::Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count: 2,
    };

    let mut game = Game::new(
        config,
        vec![green.cards.clone(), red.cards.clone()],
        12345,
        catalog,
    )
    .expect("create game");

    let mut heuristic_bots = [HeuristicBot::new(), HeuristicBot::new()];
    let mut rng = Rng::seed_from_u64(42);

    let mut measured = false;
    while game.turn_number <= 10 && !measured {
        let req = game.advance();
        if let DecisionRequest::GameOver(_) = req {
            break;
        }
        let Some(seat) = req.seat() else {
            break;
        };
        let candidates = candidate_decisions(&game);
        if candidates.is_empty() {
            break;
        }

        // On a mid-game state (turn >= 3) with a Priority request and >= 3 candidates
        if matches!(req, DecisionRequest::Priority { .. })
            && candidates.len() >= 3
            && game.turn_number >= 3
        {
            let view = game.seat_view(seat);
            let mut bot_rng = Rng::seed_from_u64(999);
            let mut bot_ctx = BotContext::new(seat, &view, &req, &mut bot_rng, &candidates, &game);
            let mut search_bot = SearchBot::new();

            let start = std::time::Instant::now();
            let decision = search_bot.decide(&mut bot_ctx);
            let elapsed = start.elapsed();
            let elapsed_ms = elapsed.as_secs_f64() * 1000.0;

            println!(
                "SearchBot default decision on mid-game state (turn {}, seat {}, {} candidates) took: {:.2} ms -> chosen: {:?}",
                game.turn_number,
                seat,
                candidates.len(),
                elapsed_ms,
                decision
            );
            measured = true;
            break;
        }

        let view = game.seat_view(seat);
        let mut bot_ctx = BotContext::new(seat, &view, &req, &mut rng, &candidates, &game);
        let choice = heuristic_bots[seat].decide(&mut bot_ctx);
        if game.submit(choice).is_err() {
            break;
        }
    }
    assert!(measured, "Should have found a mid-game state to measure");
}

fn search_vs_heuristic(
    ctx: &TestContext,
    games: u64,
    run_seed: u64,
    search: impl Fn() -> SearchBot + Send + Sync + 'static,
) -> common::MirrorResult {
    let deck = balanced_deck(ctx);
    let catalog = catalog_for(ctx, &["synthetic-balanced"]);
    common::mirror_match(
        catalog,
        deck,
        games,
        run_seed,
        move || Box::new(search()),
        || Box::new(HeuristicBot::new()),
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn test_search_beats_heuristic_fast_40_mirror_games() {
    let ctx = setup_test_environment().await;
    let start = std::time::Instant::now();
    let result = search_vs_heuristic(&ctx, 40, 20_000, || SearchBot::with_params(2, 1));
    result.report("Search(2 rollouts, depth 1) vs Heuristic mirror");
    println!("40 games in {:.1}s", start.elapsed().as_secs_f64());
    assert_eq!(result.games, [20, 20]);
    assert!(
        result.total_wins() > 20,
        "Search won {}/40 ({:.1}%), expected > 50%",
        result.total_wins(),
        result.rate()
    );
}

// Run with: MTGSIM_SLOW_TESTS=1 cargo test --release -p mtg-sim -- --ignored
#[ignore = "Slow; run in release with MTGSIM_SLOW_TESTS=1 and --ignored"]
#[tokio::test(flavor = "multi_thread")]
async fn test_search_beats_heuristic_full_100_mirror_games() {
    if !common::slow_tests_enabled("test_search_beats_heuristic_full_100_mirror_games") {
        return;
    }
    let ctx = setup_test_environment().await;
    let start = std::time::Instant::now();
    let result = search_vs_heuristic(&ctx, 100, 20_000, SearchBot::new);
    result.report("Search(defaults) vs Heuristic mirror");
    println!("100 games in {:.1}s", start.elapsed().as_secs_f64());
    assert_eq!(result.games, [50, 50]);
    assert!(
        result.total_wins() > 50,
        "Search won {}/100 ({:.1}%), expected > 50%",
        result.total_wins(),
        result.rate()
    );
}
