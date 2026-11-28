use fake_scryfall::FakeScryfallServer;
use mtg_cards::db::CardDatabase;
use mtg_cards::scryfall::ScryfallClient;
use mtg_cards::{BulkImporter, FormatKey};
use mtg_core::FormatConfig;
use mtg_sim::bot::RandomBot;
use mtg_sim::decks::{build_catalog_for_decks, load_deck};
use mtg_sim::runner::{BatchSpec, BotAssignment, DeckAssignment, GameCaps, run_batch};
use std::path::PathBuf;
use std::sync::Arc;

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
async fn test_identical_game_records_for_1_and_8_threads() {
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

    let spec_base = BatchSpec {
        games: 20,
        run_seed: 54321,
        threads: Some(1),
        config,
        caps: GameCaps {
            max_turns: 40,
            max_decisions: 1000,
        },
        catalog,
        deck_table: vec![green.cards, red.cards],
        decks: DeckAssignment::Rotate(vec![0, 1]),
        bots: BotAssignment::Uniform(Arc::new(|| Box::new(RandomBot::new()))),
    };

    // Run with 1 thread
    let mut records_1 = Vec::new();
    let spec_1 = BatchSpec {
        threads: Some(1),
        ..spec_base.clone()
    };
    run_batch(spec_1, |r| records_1.push(r));
    records_1.sort_by_key(|r| r.game);

    // Run with 8 threads
    let mut records_8 = Vec::new();
    let spec_8 = BatchSpec {
        threads: Some(8),
        ..spec_base
    };
    run_batch(spec_8, |r| records_8.push(r));
    records_8.sort_by_key(|r| r.game);

    assert_eq!(records_1.len(), 20);
    assert_eq!(records_8.len(), 20);

    for (r1, r8) in records_1.iter().zip(records_8.iter()) {
        assert_eq!(r1.game, r8.game);
        assert_eq!(r1.seed, r8.seed);
        assert_eq!(r1.turns, r8.turns);
        assert_eq!(r1.decisions, r8.decisions);
        assert_eq!(r1.capped, r8.capped);
        assert_eq!(r1.engine_error, r8.engine_error);
        assert_eq!(r1.starting_player, r8.starting_player);
        assert_eq!(r1.seats, r8.seats);
        assert_eq!(r1.decision_list, r8.decision_list);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_2000_random_games_across_2_3_4_seats_with_no_engine_errors() {
    let ctx = setup_test_environment().await;
    create_sample_decks(&ctx);

    let green = load_deck("synthetic-green", &ctx.data_dir, &ctx.db).expect("green");
    let red = load_deck("synthetic-red", &ctx.data_dir, &ctx.db).expect("red");
    let catalog = build_catalog_for_decks(&ctx.db, &[green.clone(), red.clone()]).expect("catalog");

    let num_threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);

    let seat_counts = [
        (2, 700), // 700 games of 2 seats
        (3, 650), // 650 games of 3 seats
        (4, 650), // 650 games of 4 seats
    ];

    let mut total_run = 0;

    for (seats, games) in seat_counts {
        let config = FormatConfig {
            starting_life: mtg_core::qty::Qty::from(20),
            starting_hand_size: 7,
            max_hand_size: 7,
            player_count: seats,
        };

        let spec = BatchSpec {
            games,
            run_seed: 98765 + seats as u64 * 1000,
            threads: Some(num_threads),
            config,
            caps: GameCaps {
                max_turns: 50,
                max_decisions: 1500,
            },
            catalog: catalog.clone(),
            deck_table: vec![green.cards.clone(), red.cards.clone()],
            decks: DeckAssignment::Rotate(vec![0, 1]),
            bots: BotAssignment::Uniform(Arc::new(|| Box::new(RandomBot::new()))),
        };

        let mut errors = Vec::new();
        let mut count = 0;

        run_batch(spec, |r| {
            count += 1;
            if let Some(err) = r.engine_error {
                errors.push((r.game, err));
            }
        });

        assert_eq!(count, games, "Expected {games} games for {seats} seats");
        assert!(
            errors.is_empty(),
            "Found {} engine errors in {seats}-seat games: {:?}",
            errors.len(),
            errors
        );

        total_run += count;
    }

    assert_eq!(total_run, 2000, "Must have run 2,000 total games");
    println!("Successfully ran 2,000 random games across 2, 3, and 4 seats with 0 engine errors!");
}
