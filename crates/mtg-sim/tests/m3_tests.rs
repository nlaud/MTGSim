use fake_scryfall::FakeScryfallServer;
use mtg_cards::BulkImporter;
use mtg_cards::FormatKey;
use mtg_cards::db::CardDatabase;
use mtg_cards::scryfall::ScryfallClient;
use mtg_core::FormatConfig;
use mtg_core::decision::DecisionRequest;
use mtg_core::game::Game;
use mtg_core::rng::Rng;
use mtg_sim::bot::{Bot, BotContext, candidate_decisions};
use mtg_sim::bots::heuristic::HeuristicBot;
use mtg_sim::bots::search::SearchBot;
use mtg_sim::decks::{build_catalog_for_decks, load_deck};
use mtg_sim::runner::{GameCaps, GameOptions, play_game_with_options};
use std::path::PathBuf;

struct TestContext {
    _tmp: tempfile::TempDir,
    db: CardDatabase,
    data_dir: PathBuf,
}

async fn setup_test_environment() -> TestContext {
    let fake_server = FakeScryfallServer::start(0)
        .await
        .expect("start fake scryfall");
    let tmp = tempfile::tempdir().expect("tempdir");
    let db_path = tmp.path().join("cards.sqlite");
    let db = CardDatabase::open(&db_path).expect("open db");
    let client = ScryfallClient::new(Some(&fake_server.base_url()));
    let cache_dir = tmp.path().join("cache");
    let importer = BulkImporter::new(&client, &db, &cache_dir);
    importer.update(|_| {}).expect("import bulk cards");

    let data_dir = tmp.path().join("data");
    std::fs::create_dir_all(data_dir.join("decks")).expect("create decks dir");

    TestContext {
        _tmp: tmp,
        db,
        data_dir,
    }
}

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

#[tokio::test(flavor = "multi_thread")]
async fn test_search_bot_identical_choice_for_identical_views_with_same_seed() {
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

    let game_a = Game::new(
        config,
        vec![green.cards.clone(), red.cards.clone()],
        12345,
        catalog,
    )
    .expect("game a");

    let mut det_rng = Rng::seed_from_u64(88888);
    let game_b = game_a.determinize(0, &mut det_rng);

    // Both games have identical seat view for seat 0
    assert_eq!(game_a.seat_view(0), game_b.seat_view(0));

    let req_a = DecisionRequest::Priority {
        seat: 0,
        actions: vec![],
        blocked: vec![],
    };
    let req_b = req_a.clone();

    let cands_a = candidate_decisions(&game_a);
    let cands_b = candidate_decisions(&game_b);
    assert_eq!(cands_a, cands_b);

    let view_a = game_a.seat_view(0);
    let view_b = game_b.seat_view(0);

    let mut bot_rng_a = Rng::seed_from_u64(99999);
    let mut bot_rng_b = Rng::seed_from_u64(99999);

    let mut ctx_a = BotContext::new(0, &view_a, &req_a, &mut bot_rng_a, &cands_a, &game_a);
    let mut bot_a = SearchBot::new();
    let choice_a = bot_a.decide(&mut ctx_a);

    let mut ctx_b = BotContext::new(0, &view_b, &req_b, &mut bot_rng_b, &cands_b, &game_b);
    let mut bot_b = SearchBot::new();
    let choice_b = bot_b.decide(&mut ctx_b);

    assert_eq!(
        choice_a, choice_b,
        "SearchBot must make the same choice on games differing only in hidden information"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_search_beats_heuristic_in_more_than_50_percent_of_100_games() {
    let ctx = setup_test_environment().await;
    create_sample_decks(&ctx);

    let green = load_deck("synthetic-green", &ctx.data_dir, &ctx.db).expect("green");
    let red = load_deck("synthetic-red", &ctx.data_dir, &ctx.db).expect("red");
    let catalog = build_catalog_for_decks(&ctx.db, &[green.clone(), red.clone()]).expect("catalog");

    let total_games: usize = 100;
    let config = FormatConfig {
        starting_life: mtg_core::qty::Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count: 2,
    };

    let caps = GameCaps {
        max_turns: 60,
        max_decisions: 2000,
    };

    let num_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let games_per_thread = total_games.div_ceil(num_threads);

    let search_wins = std::sync::atomic::AtomicUsize::new(0);

    std::thread::scope(|s| {
        for t in 0..num_threads {
            let start = t * games_per_thread;
            let end = (start + games_per_thread).min(total_games);
            if start >= end {
                continue;
            }

            let green_cards = green.cards.clone();
            let red_cards = red.cards.clone();
            let cat = catalog.clone();
            let cfg = config.clone();
            let search_wins_ref = &search_wins;

            s.spawn(move || {
                let mut local_wins = 0;
                for i in start..end {
                    let seed = 20_000 + i as u64;
                    let search_seat = i % 2;

                    let mut bots: Vec<Box<dyn Bot>> = Vec::with_capacity(2);
                    let mut decks = Vec::with_capacity(2);

                    if search_seat == 0 {
                        bots.push(Box::new(SearchBot::with_params(2, 1)));
                        bots.push(Box::new(HeuristicBot::new()));
                        decks.push(green_cards.clone());
                        decks.push(red_cards.clone());
                    } else {
                        bots.push(Box::new(HeuristicBot::new()));
                        bots.push(Box::new(SearchBot::with_params(2, 1)));
                        decks.push(red_cards.clone());
                        decks.push(green_cards.clone());
                    }

                    let record = play_game_with_options(
                        cfg.clone(),
                        decks,
                        seed,
                        bots,
                        cat.clone(),
                        GameOptions {
                            game_number: i as u64,
                            deck_indices: vec![0, 1],
                            caps,
                        },
                    );

                    assert!(
                        record.engine_error.is_none(),
                        "Game {i} failed with engine error: {:?}",
                        record.engine_error
                    );

                    let s_placement = record.seats[search_seat].placement;
                    let opp_placement = record.seats[1 - search_seat].placement;

                    if s_placement == 1 && opp_placement > 1 {
                        local_wins += 1;
                    }
                }
                search_wins_ref.fetch_add(local_wins, std::sync::atomic::Ordering::Relaxed);
            });
        }
    });

    let total_wins = search_wins.load(std::sync::atomic::Ordering::Relaxed);
    let win_rate = (total_wins as f64) / (total_games as f64) * 100.0;
    println!("Search vs Heuristic: {total_wins}/{total_games} wins ({win_rate:.1}%)");

    assert!(
        total_wins > 50,
        "Search bot won {total_wins}/{total_games} ({win_rate:.1}%), expected > 50%"
    );
}
