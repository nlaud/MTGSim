//! Milestone 2 tests: Heuristic bot performance against random bot.

use fake_scryfall::FakeScryfallServer;
use mtg_cards::BulkImporter;
use mtg_cards::db::CardDatabase;
use mtg_cards::format::FormatKey;
use mtg_cards::scryfall::ScryfallClient;
use mtg_core::replay::FormatConfig;
use mtg_sim::bot::{Bot, HeuristicBot, RandomBot};
use mtg_sim::decks::{build_catalog_for_decks, load_deck};
use mtg_sim::runner::{GameCaps, GameOptions, play_game_with_options};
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
async fn test_heuristic_beats_random_in_at_least_80_percent_of_200_games() {
    let ctx = setup_test_environment().await;
    create_sample_decks(&ctx);

    let green = load_deck("synthetic-green", &ctx.data_dir, &ctx.db).expect("green");
    let red = load_deck("synthetic-red", &ctx.data_dir, &ctx.db).expect("red");
    let catalog = build_catalog_for_decks(&ctx.db, &[green.clone(), red.clone()]).expect("catalog");

    let total_games = 200;
    let mut heuristic_wins = 0;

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

    for i in 0..total_games {
        let seed = 10_000 + i as u64;
        let heuristic_seat = i % 2;

        let mut bots: Vec<Box<dyn Bot>> = Vec::with_capacity(2);
        let mut decks = Vec::with_capacity(2);

        if heuristic_seat == 0 {
            bots.push(Box::new(HeuristicBot::new()));
            bots.push(Box::new(RandomBot::new()));
            decks.push(green.cards.clone());
            decks.push(red.cards.clone());
        } else {
            bots.push(Box::new(RandomBot::new()));
            bots.push(Box::new(HeuristicBot::new()));
            decks.push(red.cards.clone());
            decks.push(green.cards.clone());
        }

        let record = play_game_with_options(
            config.clone(),
            decks,
            seed,
            bots,
            catalog.clone(),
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

        let h_placement = record.seats[heuristic_seat].placement;
        let opp_placement = record.seats[1 - heuristic_seat].placement;

        if h_placement == 1 && opp_placement > 1 {
            heuristic_wins += 1;
        }
    }

    let win_rate = (heuristic_wins as f64) / (total_games as f64) * 100.0;
    println!("Heuristic vs Random: {heuristic_wins}/{total_games} wins ({win_rate:.1}%)");

    assert!(
        heuristic_wins >= 160,
        "Heuristic bot won {heuristic_wins}/{total_games} ({win_rate:.1}%), expected at least 80% (160 wins)"
    );
}
