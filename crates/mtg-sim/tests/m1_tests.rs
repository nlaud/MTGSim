//! Milestone 1 tests: Bot API, random bot, single game runner, deck loading, and fake-scryfall fixtures.

use fake_scryfall::FakeScryfallServer;
use mtg_cards::BulkImporter;
use mtg_cards::db::CardDatabase;
use mtg_cards::format::FormatKey;
use mtg_cards::scryfall::ScryfallClient;
use mtg_core::decision::DecisionRequest;
use mtg_core::game::Game;
use mtg_core::replay::FormatConfig;
use mtg_core::rng::Rng;
use mtg_sim::bot::{Bot, RandomBot, all_legal_decisions, candidate_decisions, is_legal};
use mtg_sim::decks::{build_catalog_for_decks, load_deck};
use mtg_sim::runner::{GameCaps, play_game};
use std::path::PathBuf;
use tempfile::TempDir;

struct TestContext {
    _tmp: TempDir,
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
    // 1. Text deck
    let green_txt = "Deck\n20 Synthetic Forest\n20 Synthetic Bear\n";
    std::fs::write(
        ctx.data_dir.join("decks").join("synthetic-green.txt"),
        green_txt,
    )
    .expect("write green deck");

    // 2. Json metadata deck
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
                quantity: 20,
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
async fn test_deck_loading_and_unsupported_rejection() {
    let ctx = setup_test_environment().await;
    create_sample_decks(&ctx);

    // Load from slug (.txt)
    let green = load_deck("synthetic-green", &ctx.data_dir, &ctx.db).expect("load green");
    assert_eq!(green.cards.len(), 40);

    // Load from slug (.json)
    let red = load_deck("synthetic-red", &ctx.data_dir, &ctx.db).expect("load red");
    assert_eq!(red.name, "Synthetic Red");
    assert_eq!(red.cards.len(), 40);

    // Load directly from path
    let green_path = ctx.data_dir.join("decks").join("synthetic-green.txt");
    let loaded_path =
        load_deck(green_path.to_str().unwrap(), &ctx.data_dir, &ctx.db).expect("load from path");
    assert_eq!(loaded_path.cards.len(), 40);

    // Build catalog
    let catalog = build_catalog_for_decks(&ctx.db, &[green, red]).expect("build catalog");
    assert!(
        catalog
            .get("00000000-0000-0000-0000-000000000018")
            .is_some()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn test_candidates_and_all_legal_decisions_for_2_3_4_seats() {
    let ctx = setup_test_environment().await;
    create_sample_decks(&ctx);

    let green = load_deck("synthetic-green", &ctx.data_dir, &ctx.db).expect("green");
    let red = load_deck("synthetic-red", &ctx.data_dir, &ctx.db).expect("red");
    let catalog = build_catalog_for_decks(&ctx.db, &[green.clone(), red.clone()]).expect("catalog");

    for player_count in [2, 3, 4] {
        for seed_offset in 0..3 {
            let seed = 42 + (player_count as u64) * 100 + seed_offset;
            let mut decks = Vec::new();
            for s in 0..player_count {
                if s % 2 == 0 {
                    decks.push(green.cards.clone());
                } else {
                    decks.push(red.cards.clone());
                }
            }

            let config = FormatConfig {
                starting_life: mtg_core::qty::Qty::from(20),
                starting_hand_size: 7,
                max_hand_size: 7,
                player_count,
            };

            let mut game =
                Game::new(config, decks, seed, catalog.clone()).expect("create test game");

            let mut steps = 0;
            let mut bot_rng = Rng::seed_from_u64(seed ^ 0x55aa);

            while steps < 40 {
                let req = game.advance();
                if let DecisionRequest::GameOver(_) = req {
                    break;
                }

                // 1. Candidate decisions are never empty
                let candidates = candidate_decisions(&game);
                assert!(
                    !candidates.is_empty(),
                    "player_count {player_count}, step {steps}: candidate list must never be empty for {req:?}"
                );

                // 2. Every candidate is legal
                for c in &candidates {
                    assert!(
                        is_legal(&game, c),
                        "player_count {player_count}, step {steps}: candidate {c:?} must be legal"
                    );
                }

                // 3. First 1,000 items of all_legal_decisions are legal
                let mut legal_count = 0;
                for (idx, d) in all_legal_decisions(&game).take(1000).enumerate() {
                    assert!(
                        is_legal(&game, &d),
                        "player_count {player_count}, step {steps}: item {idx} ({d:?}) must be legal"
                    );
                    legal_count += 1;
                }
                assert!(
                    legal_count > 0,
                    "player_count {player_count}, step {steps}: all_legal_decisions must yield at least one legal decision"
                );

                // Step forward using a random candidate
                let pick = bot_rng.next_bounded(candidates.len() as u64) as usize;
                game.submit(candidates[pick].clone())
                    .expect("submit candidate");
                steps += 1;
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn test_play_game_runs_to_completion_or_cap() {
    let ctx = setup_test_environment().await;
    create_sample_decks(&ctx);

    let green = load_deck("synthetic-green", &ctx.data_dir, &ctx.db).expect("green");
    let red = load_deck("synthetic-red", &ctx.data_dir, &ctx.db).expect("red");
    let catalog = build_catalog_for_decks(&ctx.db, &[green.clone(), red.clone()]).expect("catalog");

    for player_count in [2, 3, 4] {
        let mut decks = Vec::new();
        let mut bots: Vec<Box<dyn Bot>> = Vec::new();
        for s in 0..player_count {
            if s % 2 == 0 {
                decks.push(green.cards.clone());
            } else {
                decks.push(red.cards.clone());
            }
            bots.push(Box::new(RandomBot::with_name(format!("random-{s}"))));
        }

        let config = FormatConfig {
            starting_life: mtg_core::qty::Qty::from(20),
            starting_hand_size: 7,
            max_hand_size: 7,
            player_count,
        };

        let caps = GameCaps {
            max_turns: 30,
            max_decisions: 500,
            ..GameCaps::default()
        };

        let record = play_game(
            config,
            decks,
            12345 + player_count as u64,
            bots,
            caps,
            catalog.clone(),
        );

        assert!(
            record.engine_error.is_none(),
            "Game had error: {:?}",
            record.engine_error
        );
        assert_eq!(record.seats.len(), player_count);
        assert!(record.decisions > 0);
        assert!(record.turns > 0);
        assert_eq!(record.decision_list.len(), record.decisions as usize);

        // Verify placements
        let winner_count = record.seats.iter().filter(|s| s.placement == 1).count();
        assert!(
            winner_count >= 1,
            "At least one player must have placement 1"
        );
    }
}
