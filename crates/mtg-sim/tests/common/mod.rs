//! Shared test helpers: fake Scryfall database, a balanced invented deck and a mirror match harness.

#![allow(dead_code)]

use fake_scryfall::FakeScryfallServer;
use mtg_cards::BulkImporter;
use mtg_cards::db::CardDatabase;
use mtg_cards::deck_store::{DeckMetadata, ResolvedCardRef};
use mtg_cards::decklist::DeckSection;
use mtg_cards::format::FormatKey;
use mtg_cards::scryfall::ScryfallClient;
use mtg_core::catalog::CardCatalog;
use mtg_core::replay::FormatConfig;
use mtg_sim::bot::Bot;
use mtg_sim::decks::{build_catalog_for_decks, load_deck};
use mtg_sim::runner::{
    BatchSpec, BotFactory, Entrant, EntrantSchedule, GameCaps, GameRecord, run_batch,
};
use std::path::PathBuf;
use std::sync::Arc;
use tempfile::TempDir;

pub struct TestContext {
    pub _tmp: TempDir,
    pub db: CardDatabase,
    pub data_dir: PathBuf,
}

pub async fn setup_test_environment() -> TestContext {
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

fn card(name: &str, quantity: u32) -> ResolvedCardRef {
    ResolvedCardRef {
        name: name.to_string(),
        oracle_id: None,
        printing_id: None,
        quantity,
        section: DeckSection::Deck,
    }
}

/// Writes a balanced two color invented deck (lands, creatures and burn) and returns its cards.
pub fn balanced_deck(ctx: &TestContext) -> Vec<String> {
    let deck = DeckMetadata {
        name: "Synthetic Balanced".to_string(),
        format: FormatKey::Freeform,
        cards: vec![
            card("Synthetic Forest", 8),
            card("Synthetic Mountain", 8),
            card("Synthetic Trampler", 5),
            card("Synthetic Bear", 5),
            card("Synthetic Goblin", 6),
            card("Synthetic Bolt", 8),
        ],
    };
    let bytes = serde_json::to_vec_pretty(&deck).expect("serialize");
    std::fs::write(
        ctx.data_dir.join("decks").join("synthetic-balanced.json"),
        bytes,
    )
    .expect("write balanced deck");
    load_deck("synthetic-balanced", &ctx.data_dir, &ctx.db)
        .expect("load balanced deck")
        .cards
}

pub fn catalog_for(ctx: &TestContext, deck_names: &[&str]) -> Arc<dyn CardCatalog> {
    let decks: Vec<_> = deck_names
        .iter()
        .map(|n| load_deck(n, &ctx.data_dir, &ctx.db).expect("load deck"))
        .collect();
    build_catalog_for_decks(&ctx.db, &decks).expect("catalog")
}

/// Wins of the tested bot in a mirror match, overall and per seat.
#[derive(Debug, Default)]
pub struct MirrorResult {
    pub games: [u32; 2],
    pub wins: [u32; 2],
}

impl MirrorResult {
    pub fn total_games(&self) -> u32 {
        self.games.iter().sum()
    }

    pub fn total_wins(&self) -> u32 {
        self.wins.iter().sum()
    }

    pub fn rate(&self) -> f64 {
        f64::from(self.total_wins()) / f64::from(self.total_games().max(1)) * 100.0
    }

    pub fn report(&self, title: &str) {
        println!(
            "{title}: overall {}/{} ({:.1}%), seat 0 {}/{} ({:.1}%), seat 1 {}/{} ({:.1}%)",
            self.total_wins(),
            self.total_games(),
            self.rate(),
            self.wins[0],
            self.games[0],
            f64::from(self.wins[0]) / f64::from(self.games[0].max(1)) * 100.0,
            self.wins[1],
            self.games[1],
            f64::from(self.wins[1]) / f64::from(self.games[1].max(1)) * 100.0,
        );
    }
}

/// Plays `games` two seat mirror games: both seats use the same deck, and the tested bot rotates
/// evenly over both seats through the batch runner's entrant schedule.
pub fn mirror_match(
    catalog: Arc<dyn CardCatalog>,
    deck: Vec<String>,
    games: u64,
    run_seed: u64,
    tested: impl Fn() -> Box<dyn Bot> + Send + Sync + 'static,
    opponent: impl Fn() -> Box<dyn Bot> + Send + Sync + 'static,
) -> MirrorResult {
    let tested: BotFactory = Arc::new(tested);
    let opponent: BotFactory = Arc::new(opponent);
    let spec = BatchSpec {
        games,
        run_seed,
        threads: None,
        config: FormatConfig {
            starting_life: mtg_core::qty::Qty::from(20),
            starting_hand_size: 7,
            max_hand_size: 7,
            player_count: 2,
            ..Default::default()
        },
        caps: GameCaps {
            max_turns: 60,
            max_decisions: 3000,
            ..GameCaps::default()
        },
        catalog,
        deck_table: vec![deck],
        commander_table: Vec::new(),
        companion_table: Vec::new(),
        entrants: EntrantSchedule::Pool(vec![
            Entrant::new(0, tested, "tested"),
            Entrant::new(0, opponent, "opponent"),
        ]),
    };
    let mut result = MirrorResult::default();
    let mut records: Vec<GameRecord> = Vec::new();
    run_batch(spec, |r| records.push(r));
    for r in records {
        assert!(
            r.engine_error.is_none(),
            "game {} failed: {:?}",
            r.game,
            r.engine_error
        );
        let seat = r
            .seats
            .iter()
            .position(|s| s.bot == "tested")
            .expect("tested seat");
        assert_eq!(r.seats[seat].deck, r.seats[1 - seat].deck, "mirror deck");
        result.games[seat] += 1;
        if r.seats[seat].placement == 1 && r.seats[1 - seat].placement > 1 {
            result.wins[seat] += 1;
        }
    }
    result
}

/// The release-only slow tests run only when `MTGSIM_SLOW_TESTS=1`, so `cargo test -- --ignored`
/// in a debug build (the scheduled real-data CI job) does not hang on them.
pub fn slow_tests_enabled(name: &str) -> bool {
    let enabled = std::env::var("MTGSIM_SLOW_TESTS").is_ok_and(|v| v == "1");
    if !enabled {
        println!("skipping {name}: set MTGSIM_SLOW_TESTS=1 and run with --release to run it");
    }
    enabled
}

/// Writes `synthetic-green` (lands and tramplers, as text) and `synthetic-red` (lands, goblins and
/// bolts, as JSON) into the deck folder of `ctx`.
pub fn write_green_and_red_decks(ctx: &TestContext) {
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
