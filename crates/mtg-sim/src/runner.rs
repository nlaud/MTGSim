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
    let bot_names: Vec<String> = bots.iter().map(|b| b.name()).collect();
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
