//! A fixed workload of invented cards, shared by `bench-check`, the Criterion benches and tests.
//!
//! The cards come from the fake Scryfall data, so no real card data is needed.

use crate::bot::{Bot, HeuristicBot, RandomBot};
use crate::decks::build_catalog;
use crate::runner::{BatchSpec, BotFactory, Entrant, EntrantSchedule, GameCaps, run_batch};
use mtg_cards::db::CardDatabase;
use mtg_core::catalog::CardCatalog;
use mtg_core::decision::DecisionRequest;
use mtg_core::game::Game;
use mtg_core::replay::FormatConfig;
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The cards of the balanced two color invented deck: (name, copies).
const BALANCED: [(&str, usize); 6] = [
    ("Synthetic Forest", 8),
    ("Synthetic Mountain", 8),
    ("Synthetic Trampler", 5),
    ("Synthetic Bear", 5),
    ("Synthetic Goblin", 6),
    ("Synthetic Bolt", 8),
];

/// Invented deck and catalog.
pub struct Workload {
    pub catalog: Arc<dyn CardCatalog>,
    pub deck: Vec<String>,
}

/// Which bot plays a workload game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkloadBot {
    Random,
    Heuristic,
}

impl WorkloadBot {
    fn factory(self) -> BotFactory {
        match self {
            Self::Random => Arc::new(|| Box::new(RandomBot::new()) as Box<dyn Bot>),
            Self::Heuristic => Arc::new(|| Box::new(HeuristicBot::new()) as Box<dyn Bot>),
        }
    }
}

impl Workload {
    /// Builds the invented catalog in a temporary card database.
    pub fn new() -> Result<Self, String> {
        let tmp = tempfile::tempdir().map_err(|e| format!("temp dir: {e}"))?;
        let db = CardDatabase::open(&tmp.path().join("cards.sqlite"))
            .map_err(|e| format!("card database: {e}"))?;
        for card in fake_scryfall::build_synthetic_cards("http://127.0.0.1:0") {
            db.insert_card_json(&card)
                .map_err(|e| format!("insert card: {e}"))?;
        }
        let mut deck = Vec::new();
        for (name, copies) in BALANCED {
            let id = db
                .find_by_name(name)
                .map_err(|e| format!("find {name}: {e}"))?
                .into_iter()
                .next()
                .ok_or_else(|| format!("invented card {name} missing"))?;
            deck.extend(std::iter::repeat_n(id, copies));
        }
        let ids: BTreeSet<String> = deck.iter().cloned().collect();
        let catalog: Arc<dyn CardCatalog> = Arc::new(build_catalog(&db, &ids)?);
        Ok(Self { catalog, deck })
    }

    fn spec(&self, games: u64, seed: u64, bot: WorkloadBot, threads: usize) -> BatchSpec {
        let entrant = Entrant::new(0, bot.factory(), "workload");
        BatchSpec {
            games,
            run_seed: seed,
            threads: Some(threads),
            config: FormatConfig::default(),
            caps: GameCaps::default(),
            catalog: Arc::clone(&self.catalog),
            deck_table: vec![self.deck.clone()],
            commander_table: Vec::new(),
            companion_table: Vec::new(),
            entrants: EntrantSchedule::Fixed(vec![entrant.clone(), entrant]),
        }
    }

    /// Plays `games` two seat mirror games and returns how long that took.
    /// Panics if any game ends in an engine error.
    pub fn play(&self, games: u64, seed: u64, bot: WorkloadBot, threads: usize) -> Duration {
        let start = Instant::now();
        run_batch(self.spec(games, seed, bot, threads), |record| {
            assert!(
                record.engine_error.is_none(),
                "workload game {} failed: {:?}",
                record.game,
                record.engine_error
            );
        });
        start.elapsed()
    }

    /// A game state a few turns in, for clone and determinize measurements.
    pub fn mid_game(&self, seed: u64) -> Game {
        let mut game = Game::new(
            FormatConfig::default(),
            mtg_core::SeatDeck::from_mains(vec![self.deck.clone(), self.deck.clone()]),
            seed,
            Arc::clone(&self.catalog),
        )
        .expect("workload game");
        let mut bots = [HeuristicBot::new(), HeuristicBot::new()];
        let mut rng = mtg_core::rng::Rng::seed_from_u64(seed);
        while game.turn_number < 5 {
            let request = game.advance();
            let Some(seat) = request.seat() else { break };
            if matches!(request, DecisionRequest::GameOver(_)) {
                break;
            }
            let candidates = crate::bot::candidate_decisions(&game);
            let view = game.seat_view(seat);
            let mut ctx =
                crate::bot::BotContext::new(seat, &view, &request, &mut rng, &candidates, &game);
            let choice = bots[seat].decide(&mut ctx);
            game.submit(choice).expect("legal decision");
        }
        game
    }
}
