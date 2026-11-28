//! Single game runner and result records.

use crate::bot::{Bot, BotContext, candidate_decisions};
use mtg_core::catalog::CardCatalog;
use mtg_core::decision::{Decision, DecisionRequest};
use mtg_core::game::Game;
use mtg_core::invariants::generate_legal_decision;
use mtg_core::replay::FormatConfig;
use mtg_core::rng::Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;

/// Default and configurable caps for a simulated game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameCaps {
    pub max_turns: u32,
    pub max_decisions: u32,
}

impl Default for GameCaps {
    fn default() -> Self {
        Self {
            max_turns: 60,
            max_decisions: 20_000,
        }
    }
}

/// The result and statistics of one completed or capped game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRecord {
    pub game: u64,
    pub seed: u64,
    pub seats: Vec<SeatRecord>,
    pub starting_player: usize,
    pub turns: u32,
    pub decisions: u32,
    pub capped: bool,
    pub engine_error: Option<String>,
    pub decision_list: Vec<Decision>,
}

/// The record of one seat in a game.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatRecord {
    pub deck: usize,
    pub bot: String,
    pub placement: u8,
    pub mulligans: u32,
    pub refused_decisions: u32,
}

/// Extra options for a simulated game.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOptions {
    pub game_number: u64,
    pub deck_indices: Vec<usize>,
    pub caps: GameCaps,
    pub bot_names: Option<Vec<String>>,
}

/// Plays one game to completion, cap, or error with the provided bots and configuration.
pub fn play_game(
    config: FormatConfig,
    decks: Vec<Vec<String>>,
    seed: u64,
    bots: Vec<Box<dyn Bot>>,
    caps: GameCaps,
    catalog: Arc<dyn CardCatalog>,
) -> GameRecord {
    let deck_indices: Vec<usize> = (0..decks.len()).collect();
    let options = GameOptions {
        game_number: 0,
        deck_indices,
        caps,
        bot_names: None,
    };
    play_game_with_options(config, decks, seed, bots, catalog, options)
}

/// Plays one game with explicit options (game index, deck table indices, caps).
pub fn play_game_with_options(
    config: FormatConfig,
    decks: Vec<Vec<String>>,
    seed: u64,
    mut bots: Vec<Box<dyn Bot>>,
    catalog: Arc<dyn CardCatalog>,
    options: GameOptions,
) -> GameRecord {
    let player_count = config.player_count;
    let bot_names: Vec<String> = if let Some(names) = options.bot_names {
        names
    } else {
        bots.iter().map(|b| b.name()).collect()
    };
    let caps = options.caps;
    let deck_indices = if options.deck_indices.is_empty() {
        (0..player_count).collect()
    } else {
        options.deck_indices
    };

    let mut decision_list = Vec::new();
    let mut refused_decisions = vec![0u32; player_count];
    let mut elimination_history: Vec<Vec<usize>> = Vec::new();
    let mut eliminated_set: HashSet<usize> = HashSet::new();

    let mut bot_rng = Rng::seed_from_u64(seed ^ 0x9e3779b97f4a7c15);
    let mut starting_player = 0;
    let mut turns = 0;
    let mut decisions = 0;
    let mut capped = false;
    let mut engine_error = None;
    let mut mulligans = vec![0u32; player_count];

    let run_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut game = match Game::new(config, decks, seed, catalog) {
            Ok(g) => g,
            Err(e) => {
                return (None, Some(format!("Failed to initialize game: {e}")), false);
            }
        };

        starting_player = game.starting_player;

        loop {
            // Check turn and decision caps
            if game.turn_number > caps.max_turns || decisions >= caps.max_decisions {
                turns = game.turn_number;
                for (s, p) in game.players.iter().enumerate() {
                    mulligans[s] = p.mulligan_count;
                }
                return (Some(game), None, true);
            }

            let req = game.advance();

            // Track eliminations
            let mut newly_lost = Vec::new();
            for (seat, p) in game.players.iter().enumerate() {
                if p.lost && !eliminated_set.contains(&seat) {
                    eliminated_set.insert(seat);
                    newly_lost.push(seat);
                }
            }
            if !newly_lost.is_empty() {
                elimination_history.push(newly_lost);
            }

            if let DecisionRequest::GameOver(_) = req {
                turns = game.turn_number;
                for (s, p) in game.players.iter().enumerate() {
                    mulligans[s] = p.mulligan_count;
                }
                return (Some(game), None, false);
            }

            let seat = match req.seat() {
                Some(s) => s,
                None => {
                    turns = game.turn_number;
                    for (s, p) in game.players.iter().enumerate() {
                        mulligans[s] = p.mulligan_count;
                    }
                    return (Some(game), None, false);
                }
            };

            let candidates = candidate_decisions(&game);
            if candidates.is_empty() {
                turns = game.turn_number;
                for (s, p) in game.players.iter().enumerate() {
                    mulligans[s] = p.mulligan_count;
                }
                return (
                    Some(game),
                    Some("Candidate decisions list was empty".to_string()),
                    false,
                );
            }

            let view = game.seat_view(seat);
            let mut ctx = BotContext::new(seat, &view, &req, &mut bot_rng, &candidates, &game);
            let choice = bots[seat].decide(&mut ctx);

            match game.submit(choice.clone()) {
                Ok(()) => {
                    decisions += 1;
                    decision_list.push(choice);
                }
                Err(_) => {
                    refused_decisions[seat] += 1;
                    // Replace refused decision with legal decision generator
                    if let Some(legal) = generate_legal_decision(&game, &mut bot_rng) {
                        if let Err(e) = game.submit(legal.clone()) {
                            turns = game.turn_number;
                            for (s, p) in game.players.iter().enumerate() {
                                mulligans[s] = p.mulligan_count;
                            }
                            return (
                                Some(game),
                                Some(format!("Fallback decision failed: {e}")),
                                false,
                            );
                        }
                        decisions += 1;
                        decision_list.push(legal);
                    } else {
                        turns = game.turn_number;
                        for (s, p) in game.players.iter().enumerate() {
                            mulligans[s] = p.mulligan_count;
                        }
                        return (
                            Some(game),
                            Some(
                                "Could not generate legal decision for refused request".to_string(),
                            ),
                            false,
                        );
                    }
                }
            }
        }
    }));

    let (final_game, game_error, was_capped) = match run_res {
        Ok((g, err, cap)) => (g, err, cap),
        Err(panic_err) => {
            let msg = if let Some(s) = panic_err.downcast_ref::<&str>() {
                s.to_string()
            } else if let Some(s) = panic_err.downcast_ref::<String>() {
                s.clone()
            } else {
                "Unknown panic during game execution".to_string()
            };
            (None, Some(format!("Panic: {msg}")), false)
        }
    };

    if was_capped {
        capped = true;
    }
    if let Some(err) = game_error {
        engine_error = Some(err);
    }

    let alive: Vec<usize> = if let Some(ref g) = final_game {
        g.players
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.lost)
            .map(|(i, _)| i)
            .collect()
    } else {
        (0..player_count)
            .filter(|s| !eliminated_set.contains(s))
            .collect()
    };

    let placements = calculate_placements(player_count, &alive, &elimination_history);

    let mut seats = Vec::with_capacity(player_count);
    for s in 0..player_count {
        seats.push(SeatRecord {
            deck: deck_indices.get(s).copied().unwrap_or(s),
            bot: bot_names.get(s).cloned().unwrap_or_default(),
            placement: placements.get(s).copied().unwrap_or(1),
            mulligans: mulligans.get(s).copied().unwrap_or(0),
            refused_decisions: refused_decisions.get(s).copied().unwrap_or(0),
        });
    }

    GameRecord {
        game: options.game_number,
        seed,
        seats,
        starting_player,
        turns,
        decisions,
        capped,
        engine_error,
        decision_list,
    }
}

/// Calculates placements (1 = winner; by elimination order; seats alive at a cap or draw share a place).
pub fn calculate_placements(
    player_count: usize,
    alive: &[usize],
    elimination_history: &[Vec<usize>],
) -> Vec<u8> {
    let mut placements = vec![1u8; player_count];

    if !alive.is_empty() {
        for &seat in alive {
            if seat < player_count {
                placements[seat] = 1;
            }
        }
        let mut next_rank = 1 + alive.len() as u8;
        for group in elimination_history.iter().rev() {
            for &seat in group {
                if seat < player_count {
                    placements[seat] = next_rank;
                }
            }
            next_rank = next_rank.saturating_add(group.len() as u8);
        }
    } else {
        // Draw / mutual elimination
        let mut next_rank = 1u8;
        for group in elimination_history.iter().rev() {
            for &seat in group {
                if seat < player_count {
                    placements[seat] = next_rank;
                }
            }
            next_rank = next_rank.saturating_add(group.len() as u8);
        }
    }

    placements
}

/// Splits a 64-bit seed and game number using SplitMix64.
pub fn splitmix64(seed: u64, game_number: u64) -> u64 {
    let mut sm = mtg_core::rng::SplitMix64::new(
        seed.wrapping_add(game_number.wrapping_mul(0x9e3779b97f4a7c15)),
    );
    sm.next_u64()
}

/// Bot factory producing a boxed Bot.
pub type BotFactory = Arc<dyn Fn() -> Box<dyn Bot> + Send + Sync>;

/// An entrant in a tournament or batch run: a deck index, a bot factory, and a human-readable label.
#[derive(Clone)]
pub struct Entrant {
    pub deck: usize,
    pub bot: BotFactory,
    pub label: String,
}

impl Entrant {
    pub fn new(deck: usize, bot: BotFactory, label: impl Into<String>) -> Self {
        Self {
            deck,
            bot,
            label: label.into(),
        }
    }
}

impl std::fmt::Debug for Entrant {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Entrant")
            .field("deck", &self.deck)
            .field("label", &self.label)
            .finish()
    }
}

/// Entrant assignment strategy for batch runs.
#[derive(Clone, Debug)]
pub enum EntrantSchedule {
    /// Fixed entrants per seat (length >= player_count).
    Fixed(Vec<Entrant>),
    /// Pool of entrants (pool.len() >= player_count).
    /// Cycles through every combination of `player_count` distinct entrants (all pods),
    /// and within each pod through every cyclic seat rotation.
    Pool(Vec<Entrant>),
}

/// Generates all combination index tuples of size k from n items in lexicographical order.
fn combinations_indices(n: usize, k: usize) -> Vec<Vec<usize>> {
    let mut result = Vec::new();
    if k == 0 || k > n {
        return result;
    }
    let mut current = (0..k).collect::<Vec<_>>();
    loop {
        result.push(current.clone());
        let mut i = k;
        while i > 0 && current[i - 1] == n - k + (i - 1) {
            i -= 1;
        }
        if i == 0 {
            break;
        }
        current[i - 1] += 1;
        for j in i..k {
            current[j] = current[j - 1] + 1;
        }
    }
    result
}

/// Builds the cyclic schedule of pods for the given entrant specification.
/// For `Fixed(entrants)`, returns a single pod.
/// For `Pool(entrants)`, returns all combinations of `player_count` distinct entrants,
/// each expanded into all `player_count` cyclic seat rotations.
pub fn build_entrant_schedule(
    entrants: &EntrantSchedule,
    player_count: usize,
) -> Vec<Vec<Entrant>> {
    match entrants {
        EntrantSchedule::Fixed(fixed) => {
            if fixed.is_empty() {
                Vec::new()
            } else {
                vec![fixed.iter().take(player_count).cloned().collect()]
            }
        }
        EntrantSchedule::Pool(pool) => {
            assert!(
                pool.len() >= player_count,
                "Entrant pool size ({}) must be >= player_count ({})",
                pool.len(),
                player_count
            );
            if player_count == 0 {
                return Vec::new();
            }

            let combo_indices = combinations_indices(pool.len(), player_count);
            let mut schedule = Vec::with_capacity(combo_indices.len() * player_count);

            for combo in combo_indices {
                let pod: Vec<Entrant> = combo.iter().map(|&idx| pool[idx].clone()).collect();
                for shift in 0..player_count {
                    let rotated: Vec<Entrant> = (0..player_count)
                        .map(|seat| pod[(seat + shift) % player_count].clone())
                        .collect();
                    schedule.push(rotated);
                }
            }

            schedule
        }
    }
}

/// Specification for a batch simulation run.
#[derive(Clone)]
pub struct BatchSpec {
    pub games: u64,
    pub run_seed: u64,
    pub threads: Option<usize>,
    pub config: FormatConfig,
    pub caps: GameCaps,
    pub catalog: Arc<dyn CardCatalog>,
    pub deck_table: Vec<Vec<String>>,
    pub entrants: EntrantSchedule,
}

/// Executes a batch of games across multiple worker threads, streaming results as they finish.
pub fn run_batch(spec: BatchSpec, mut on_game: impl FnMut(GameRecord)) {
    if spec.games == 0 {
        return;
    }

    let player_count = spec.config.player_count;
    let schedule = build_entrant_schedule(&spec.entrants, player_count);
    assert!(!schedule.is_empty(), "Entrant schedule cannot be empty");

    let num_threads = spec.threads.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(4)
    });

    let (tx, rx) = std::sync::mpsc::channel::<GameRecord>();
    let next_game = Arc::new(std::sync::atomic::AtomicU64::new(0));

    std::thread::scope(|s| {
        for _ in 0..num_threads {
            let tx = tx.clone();
            let next_game = Arc::clone(&next_game);
            let spec = &spec;
            let schedule = &schedule;

            s.spawn(move || {
                loop {
                    let game_num = next_game.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if game_num >= spec.games {
                        break;
                    }

                    let seed = splitmix64(spec.run_seed, game_num);
                    let pod = &schedule[game_num as usize % schedule.len()];
                    let deck_indices: Vec<usize> = pod.iter().map(|e| e.deck).collect();
                    let bot_names: Vec<String> = pod.iter().map(|e| e.label.clone()).collect();
                    let decks: Vec<Vec<String>> = deck_indices
                        .iter()
                        .map(|&idx| spec.deck_table.get(idx).cloned().unwrap_or_default())
                        .collect();
                    let bots: Vec<Box<dyn Bot>> = pod.iter().map(|e| (e.bot)()).collect();

                    let options = GameOptions {
                        game_number: game_num,
                        deck_indices,
                        caps: spec.caps,
                        bot_names: Some(bot_names),
                    };

                    let record = play_game_with_options(
                        spec.config.clone(),
                        decks,
                        seed,
                        bots,
                        Arc::clone(&spec.catalog),
                        options,
                    );

                    if tx.send(record).is_err() {
                        break;
                    }
                }
            });
        }
        // Drop the channel sender in the main thread so rx closes when all workers finish
        drop(tx);

        for record in rx {
            on_game(record);
        }
    });
}
