//! Single game runner and result records.

use crate::bot::{Bot, BotContext};
use mtg_core::catalog::CardCatalog;
use mtg_core::decision::{Decision, DecisionRequest};
use mtg_core::game::Game;
use mtg_core::invariants::generate_legal_decision;
use mtg_core::object::GroupId;
use mtg_core::replay::{FormatConfig, SeatDeck};
use mtg_core::rng::Rng;
use mtg_core::turn::{Phase, Step};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Default and configurable caps for a simulated game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameCaps {
    pub max_turns: u32,
    pub max_decisions: u32,
    /// Decisions one seat may make in one step before the runner counts a bot loop and passes
    /// priority for it.
    pub max_step_decisions: u32,
}

impl Default for GameCaps {
    fn default() -> Self {
        Self {
            max_turns: 60,
            max_decisions: 20_000,
            max_step_decisions: 200,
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
    /// How many times a seat made too many decisions in one step and the runner passed for it.
    #[serde(default)]
    pub bot_loops: u32,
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
    let decks = SeatDeck::from_mains(decks);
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
    decks: Vec<SeatDeck>,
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
    let mut eliminations = EliminationOrder::new(player_count);

    let mut bot_rng = Rng::seed_from_u64(seed ^ 0x9e3779b97f4a7c15);
    let mut starting_player = 0;
    let mut turns = 0;
    let mut decisions = 0;
    let mut capped = false;
    let mut engine_error = None;
    let mut mulligans = vec![0u32; player_count];
    let mut guard = LoopGuard::new(player_count, caps.max_step_decisions);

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

            eliminations.observe(&game);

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

            // Passing is the only choice when no action is available, so skip the bot.
            let only_pass = matches!(
                &req,
                DecisionRequest::Priority { actions, .. } if actions.is_empty()
            );
            guard.enter_window(game.turn_number, game.phase, game.step);
            let choice = if only_pass {
                Decision::PassPriority
            } else if guard.exceeds_step_limit(seat) {
                guard.bot_loops += 1;
                guard.fired_in_window += 1;
                if guard.fired_in_window >= MAX_LOOPS_PER_STEP {
                    // Passing did not end it: the game itself loops, so stop the game.
                    turns = game.turn_number;
                    for (s, p) in game.players.iter().enumerate() {
                        mulligans[s] = p.mulligan_count;
                    }
                    return (Some(game), None, true);
                }
                guard.fallback_for_loop(&game, &req, &mut bot_rng)
            } else {
                let mut ctx = BotContext::lazy(seat, &req, &mut bot_rng, &game)
                    .with_excluded_casts(guard.excluded_casts(seat));
                let decision = bots[game.deciding_seat(seat)].decide(&mut ctx);
                guard.sanitize(seat, decision, &req)
            };
            match game.submit(choice.clone()) {
                Ok(()) => {
                    guard.record(seat, &choice, &req);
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
                                Some(format!("Fallback decision {legal:?} failed: {e}")),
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

    if let Some(ref g) = final_game {
        eliminations.observe(g);
    }
    let placements = eliminations.placements();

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
        bot_loops: guard.bot_loops,
        engine_error,
        decision_list,
    }
}

/// How often the step limit may fire in one step before the game is stopped as looping.
const MAX_LOOPS_PER_STEP: u32 = 3;

/// Keeps a bot from looping inside one step of a game.
///
/// A seat that cancels a cast may not cast the same group again until the step changes or the
/// seat does something else, and a seat that makes too many decisions in one step without the
/// game moving on is made to pass.
struct LoopGuard {
    window: Option<(u32, Phase, Step)>,
    /// Per seat, the group of the last cast started in this window.
    last_cast: Vec<Option<GroupId>>,
    /// Per seat, the groups whose cast was cancelled in this window.
    cancelled: Vec<Vec<GroupId>>,
    /// Per seat, the decisions made in this window.
    step_decisions: Vec<u32>,
    max_step_decisions: u32,
    bot_loops: u32,
    /// How often the step limit fired in this window.
    fired_in_window: u32,
}

impl LoopGuard {
    fn new(seats: usize, max_step_decisions: u32) -> Self {
        Self {
            window: None,
            last_cast: vec![None; seats],
            cancelled: vec![Vec::new(); seats],
            step_decisions: vec![0; seats],
            max_step_decisions,
            bot_loops: 0,
            fired_in_window: 0,
        }
    }

    /// Starts a new window when the turn or the step changed.
    fn enter_window(&mut self, turn: u32, phase: Phase, step: Step) {
        let key = (turn, phase, step);
        if self.window != Some(key) {
            self.window = Some(key);
            self.fired_in_window = 0;
            for seat in 0..self.last_cast.len() {
                self.last_cast[seat] = None;
                self.cancelled[seat].clear();
                self.step_decisions[seat] = 0;
            }
        }
    }

    fn exceeds_step_limit(&self, seat: usize) -> bool {
        self.max_step_decisions > 0 && self.step_decisions[seat] >= self.max_step_decisions
    }

    fn excluded_casts(&self, seat: usize) -> Vec<GroupId> {
        self.cancelled[seat].clone()
    }

    /// Replaces a cast of a group that the seat already cancelled in this window with a pass.
    fn sanitize(&self, seat: usize, decision: Decision, req: &DecisionRequest) -> Decision {
        match &decision {
            Decision::CastSpell { group_id }
                if matches!(req, DecisionRequest::Priority { .. })
                    && self.cancelled[seat].contains(group_id) =>
            {
                Decision::PassPriority
            }
            _ => decision,
        }
    }

    /// What the runner does for a seat that loops: pass priority, or back out of what it started.
    fn fallback_for_loop(&mut self, game: &Game, req: &DecisionRequest, rng: &mut Rng) -> Decision {
        self.step_decisions[req.seat().unwrap_or(0)] = 0;
        match req {
            DecisionRequest::Priority { .. } => Decision::PassPriority,
            _ if req.cancellable() => Decision::CancelCast,
            _ => generate_legal_decision(game, rng).unwrap_or(Decision::PassPriority),
        }
    }

    /// Notes a decision the game accepted.
    fn record(&mut self, seat: usize, decision: &Decision, req: &DecisionRequest) {
        self.step_decisions[seat] += 1;
        match decision {
            Decision::CastSpell { group_id } => self.last_cast[seat] = Some(*group_id),
            Decision::CancelCast => {
                if let Some(group) = self.last_cast[seat].take()
                    && !self.cancelled[seat].contains(&group)
                {
                    self.cancelled[seat].push(group);
                }
            }
            _ => {
                // Any other action at priority changes the game, so a cancelled spell may be
                // worth casting again.
                if matches!(req, DecisionRequest::Priority { .. }) {
                    self.cancelled[seat].clear();
                }
            }
        }
    }
}

/// The order in which seats left a game, for placements.
///
/// Call [`EliminationOrder::observe`] after every `Game::advance`: seats that lost since the last
/// call leave together, and the seats still in the game share first place.
#[derive(Clone, Debug)]
pub struct EliminationOrder {
    player_count: usize,
    eliminated: HashSet<usize>,
    history: Vec<Vec<usize>>,
}

impl EliminationOrder {
    pub fn new(player_count: usize) -> Self {
        Self {
            player_count,
            eliminated: HashSet::new(),
            history: Vec::new(),
        }
    }

    /// Records the seats that have lost since the last call.
    pub fn observe(&mut self, game: &Game) {
        let mut newly_lost = Vec::new();
        for (seat, p) in game.players.iter().enumerate() {
            if p.lost && self.eliminated.insert(seat) {
                newly_lost.push(seat);
            }
        }
        if !newly_lost.is_empty() {
            self.history.push(newly_lost);
        }
    }

    /// The placement of every seat: 1 for the seats still in the game, then one place more for
    /// each seat or group of seats that left, the last to leave first.
    pub fn placements(&self) -> Vec<u8> {
        let alive: Vec<usize> = (0..self.player_count)
            .filter(|s| !self.eliminated.contains(s))
            .collect();
        calculate_placements(self.player_count, &alive, &self.history)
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
    /// The commanders of every deck of `deck_table` (rule 903.6). Empty when no deck has one.
    pub commander_table: Vec<Vec<String>>,
    /// The companion of every deck of `deck_table` (rule 702.139a). Empty when no deck has one.
    pub companion_table: Vec<Option<String>>,
    pub entrants: EntrantSchedule,
}

/// Executes a batch of games across multiple worker threads, streaming results as they finish.
pub fn run_batch(spec: BatchSpec, on_game: impl FnMut(GameRecord)) {
    run_batch_until(spec, &AtomicBool::new(false), on_game);
}

/// Runs a batch like [`run_batch`] until `stop` is set.
///
/// After `stop` is set, no worker starts a new game. The games already started still finish and
/// reach `on_game`, so the games played are always complete.
pub fn run_batch_until(spec: BatchSpec, stop: &AtomicBool, mut on_game: impl FnMut(GameRecord)) {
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
    let next_game = Arc::new(AtomicU64::new(0));

    std::thread::scope(|s| {
        for _ in 0..num_threads {
            let tx = tx.clone();
            let next_game = Arc::clone(&next_game);
            let spec = &spec;
            let schedule = &schedule;

            s.spawn(move || {
                loop {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let game_num = next_game.fetch_add(1, Ordering::Relaxed);
                    if game_num >= spec.games {
                        break;
                    }

                    let seed = splitmix64(spec.run_seed, game_num);
                    let pod = &schedule[game_num as usize % schedule.len()];
                    let deck_indices: Vec<usize> = pod.iter().map(|e| e.deck).collect();
                    let bot_names: Vec<String> = pod.iter().map(|e| e.label.clone()).collect();
                    let decks: Vec<SeatDeck> = deck_indices
                        .iter()
                        .map(|&idx| SeatDeck {
                            main: spec.deck_table.get(idx).cloned().unwrap_or_default(),
                            commanders: spec.commander_table.get(idx).cloned().unwrap_or_default(),
                            commander_colors: Vec::new(),
                            companion: spec.companion_table.get(idx).cloned().flatten(),
                            sideboard: Vec::new(),
                            stickers: Vec::new(),
                            circled: Vec::new(),
                        })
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

#[cfg(test)]
mod elimination_tests {
    use super::*;
    use mtg_core::SimpleCatalog;

    fn three_seat_game() -> Game {
        let config = FormatConfig {
            player_count: 3,
            starting_hand_size: 0,
            ..FormatConfig::default()
        };
        Game::new(
            config,
            mtg_core::SeatDeck::from_mains(vec![Vec::new(); 3]),
            1,
            Arc::new(SimpleCatalog::new()),
        )
        .expect("game")
    }

    #[test]
    fn seats_place_by_the_order_they_left_the_game() {
        let mut game = three_seat_game();
        let mut order = EliminationOrder::new(3);
        order.observe(&game);
        assert_eq!(order.placements(), vec![1, 1, 1]);
        game.players[2].lost = true;
        order.observe(&game);
        assert_eq!(order.placements(), vec![1, 1, 3]);
        game.players[0].lost = true;
        order.observe(&game);
        assert_eq!(order.placements(), vec![2, 1, 3]);
        // Seats that lose at the same time share a place.
        let mut game = three_seat_game();
        let mut order = EliminationOrder::new(3);
        game.players[0].lost = true;
        game.players[1].lost = true;
        order.observe(&game);
        assert_eq!(order.placements(), vec![2, 2, 1]);
    }
}

#[cfg(test)]
mod loop_guard_tests {
    use super::*;

    fn priority() -> DecisionRequest {
        DecisionRequest::Priority {
            seat: 0,
            actions: Vec::new(),
            blocked: Vec::new(),
            blocked_abilities: Vec::new(),
        }
    }

    #[test]
    fn a_cancelled_cast_is_replaced_by_a_pass_until_the_step_changes() {
        let mut guard = LoopGuard::new(2, 200);
        guard.enter_window(1, Phase::PreCombatMain, Step::PreCombatMain);
        let cast = Decision::CastSpell {
            group_id: GroupId(7),
        };
        guard.record(0, &cast, &priority());
        guard.record(
            0,
            &Decision::CancelCast,
            &DecisionRequest::DiscardToHandSize {
                seat: 0,
                count: 0,
                cards: Vec::new(),
            },
        );
        assert_eq!(guard.excluded_casts(0), vec![GroupId(7)]);
        assert_eq!(
            guard.sanitize(0, cast.clone(), &priority()),
            Decision::PassPriority
        );
        // Another seat is not held back.
        assert_eq!(guard.sanitize(1, cast.clone(), &priority()), cast);
        guard.enter_window(1, Phase::Combat, Step::BeginningOfCombat);
        assert!(guard.excluded_casts(0).is_empty());
        assert_eq!(guard.sanitize(0, cast.clone(), &priority()), cast);
    }

    #[test]
    fn a_seat_that_makes_too_many_decisions_in_a_step_hits_the_limit() {
        let mut guard = LoopGuard::new(2, 3);
        guard.enter_window(1, Phase::PreCombatMain, Step::PreCombatMain);
        for _ in 0..3 {
            assert!(!guard.exceeds_step_limit(0));
            guard.record(0, &Decision::PassPriority, &priority());
        }
        assert!(guard.exceeds_step_limit(0));
        assert!(!guard.exceeds_step_limit(1));
        guard.enter_window(1, Phase::Combat, Step::BeginningOfCombat);
        assert!(!guard.exceeds_step_limit(0));
    }
}
