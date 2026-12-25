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
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub use mtg_core::calculate_placements;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameCaps {
    pub max_turns: u32,
    pub max_decisions: u32,
    pub seat_decisions_per_step_before_pass: u32,
}

impl Default for GameCaps {
    fn default() -> Self {
        Self {
            max_turns: 60,
            max_decisions: 20_000,
            seat_decisions_per_step_before_pass: 200,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRecord {
    pub game: u64,
    pub seed: u64,
    pub seats: Vec<SeatRecord>,
    pub starting_player: usize,
    pub turns: u32,
    pub decisions: u32,
    pub capped: bool,
    #[serde(default)]
    pub bot_loops: u32,
    pub engine_error: Option<String>,
    pub decision_list: Vec<Decision>,
}

impl GameRecord {
    fn not_started(seed: u64, options: GameOptions, error: String) -> Self {
        let bot_names = options.bot_names.unwrap_or_default();
        let seats = options
            .deck_indices
            .iter()
            .enumerate()
            .map(|(seat, &deck)| SeatRecord {
                deck,
                bot: bot_names.get(seat).cloned().unwrap_or_default(),
                placement: 1,
                mulligans: 0,
                refused_decisions: 0,
            })
            .collect();
        Self {
            game: options.game_number,
            seed,
            seats,
            starting_player: 0,
            turns: 0,
            decisions: 0,
            capped: false,
            bot_loops: 0,
            engine_error: Some(error),
            decision_list: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeatRecord {
    pub deck: usize,
    pub bot: String,
    pub placement: u8,
    pub mulligans: u32,
    pub refused_decisions: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOptions {
    pub game_number: u64,
    pub deck_indices: Vec<usize>,
    pub caps: GameCaps,
    pub bot_names: Option<Vec<String>>,
    #[serde(default)]
    pub record_activity: bool,
}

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
        record_activity: false,
    };
    play_game_with_options(config, decks, seed, bots, catalog, options)
}

pub fn play_game_with_options(
    config: FormatConfig,
    decks: Vec<SeatDeck>,
    seed: u64,
    bots: Vec<Box<dyn Bot>>,
    catalog: Arc<dyn CardCatalog>,
    options: GameOptions,
) -> GameRecord {
    play_game_with_activity(config, decks, seed, bots, catalog, options).0
}

pub fn play_game_with_activity(
    config: FormatConfig,
    decks: Vec<SeatDeck>,
    seed: u64,
    mut bots: Vec<Box<dyn Bot>>,
    catalog: Arc<dyn CardCatalog>,
    options: GameOptions,
) -> (GameRecord, Option<mtg_core::ActivityRecorder>) {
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

    let mut bot_rng = Rng::seed_from_u64(seed ^ 0x9e3779b97f4a7c15);
    let mut starting_player = 0;
    let mut turns = 0;
    let mut decisions = 0;
    let mut capped = false;
    let mut engine_error = None;
    let mut mulligans = vec![0u32; player_count];
    let mut guard = LoopGuard::new(player_count, caps.seat_decisions_per_step_before_pass);

    let run_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut game = match Game::new(config, decks, seed, catalog) {
            Ok(g) => g,
            Err(e) => {
                return (None, Some(format!("Failed to initialize game: {e}")), false);
            }
        };
        if options.record_activity {
            game.enable_activity_recording();
        }

        starting_player = game.starting_player;

        loop {
            if game.turn_number > caps.max_turns || decisions >= caps.max_decisions {
                turns = game.turn_number;
                for (s, p) in game.players.iter().enumerate() {
                    mulligans[s] = p.mulligan_count;
                }
                return (Some(game), None, true);
            }

            let req = game.advance();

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

            let only_pass = matches!(
                &req,
                DecisionRequest::Priority { actions, .. } if actions.is_empty()
            );
            guard.enter_window(game.turn_number, game.phase, game.step);
            let choice = if only_pass {
                Some(Decision::PassPriority)
            } else if guard.exceeds_step_limit(seat) {
                guard.bot_loops += 1;
                guard.fired_in_window += 1;
                if guard.fired_in_window >= MAX_LOOPS_PER_STEP {
                    turns = game.turn_number;
                    for (s, p) in game.players.iter().enumerate() {
                        mulligans[s] = p.mulligan_count;
                    }
                    return (Some(game), None, true);
                }
                Some(guard.fallback_for_loop(&game, &req, &mut bot_rng))
            } else {
                let mut ctx = BotContext::lazy(seat, &req, &mut bot_rng, &game)
                    .with_excluded_casts(guard.excluded_casts(seat));
                bots[game.deciding_seat(seat)]
                    .decide(&mut ctx)
                    .map(|decision| guard.sanitize(seat, decision, &req))
            };
            let accepted = choice.filter(|choice| game.submit(choice.clone()).is_ok());
            match accepted {
                Some(choice) => {
                    guard.record(seat, &choice, &req);
                    if let DecisionRequest::ChooseX {
                        assists: Some(caster),
                        ..
                    } = &req
                        && game.pending_cast.is_none()
                    {
                        guard.give_up_last_cast(*caster);
                    }
                    decisions += 1;
                    decision_list.push(choice);
                }
                None => {
                    refused_decisions[seat] += 1;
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

    let placements = final_game
        .as_ref()
        .map_or_else(|| vec![1; player_count], Game::placements);
    let activity = final_game.and_then(|mut g| g.take_activity_recorder());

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

    (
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
        },
        activity,
    )
}

const MAX_LOOPS_PER_STEP: u32 = 3;

struct LoopGuard {
    window: Option<(u32, Phase, Step)>,
    last_cast: Vec<Option<GroupId>>,
    cancelled: Vec<Vec<GroupId>>,
    just_cancelled: Vec<bool>,
    step_decisions: Vec<u32>,
    seat_decisions_per_step_before_pass: u32,
    bot_loops: u32,
    fired_in_window: u32,
}

impl LoopGuard {
    fn new(seats: usize, seat_decisions_per_step_before_pass: u32) -> Self {
        Self {
            window: None,
            last_cast: vec![None; seats],
            cancelled: vec![Vec::new(); seats],
            just_cancelled: vec![false; seats],
            step_decisions: vec![0; seats],
            seat_decisions_per_step_before_pass,
            bot_loops: 0,
            fired_in_window: 0,
        }
    }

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
        self.seat_decisions_per_step_before_pass > 0
            && self.step_decisions[seat] >= self.seat_decisions_per_step_before_pass
    }

    fn excluded_casts(&self, seat: usize) -> Vec<GroupId> {
        self.cancelled[seat].clone()
    }

    fn sanitize(&self, seat: usize, decision: Decision, req: &DecisionRequest) -> Decision {
        match &decision {
            Decision::CastSpell { group_id }
                if matches!(req, DecisionRequest::Priority { .. })
                    && self.cancelled[seat].contains(group_id) =>
            {
                Decision::PassPriority
            }
            Decision::ChooseOptional { accept: true } if self.just_cancelled[seat] => {
                Decision::ChooseOptional { accept: false }
            }
            _ => decision,
        }
    }

    fn fallback_for_loop(&mut self, game: &Game, req: &DecisionRequest, rng: &mut Rng) -> Decision {
        self.step_decisions[req.seat().unwrap_or(0)] = 0;
        match req {
            DecisionRequest::Priority { .. } => Decision::PassPriority,
            _ if req.cancellable() => Decision::CancelCast,
            _ => generate_legal_decision(game, rng).unwrap_or(Decision::PassPriority),
        }
    }

    /// The helper paid too little for the spell of the caster, so the cast was taken back
    /// (rule 702.132a): the bot does not try it again before it does something else.
    fn give_up_last_cast(&mut self, caster: usize) {
        if let Some(group) = self.last_cast[caster].take()
            && !self.cancelled[caster].contains(&group)
        {
            self.cancelled[caster].push(group);
        }
    }

    fn record(&mut self, seat: usize, decision: &Decision, req: &DecisionRequest) {
        self.step_decisions[seat] += 1;
        self.just_cancelled[seat] = matches!(decision, Decision::CancelCast);
        match decision {
            Decision::CastSpell { group_id } => self.last_cast[seat] = Some(*group_id),
            Decision::CancelCast => {
                self.give_up_last_cast(seat);
            }
            _ => {
                if matches!(req, DecisionRequest::Priority { .. }) {
                    self.cancelled[seat].clear();
                }
            }
        }
    }
}

pub fn splitmix64(seed: u64, game_number: u64) -> u64 {
    let mut sm = mtg_core::rng::SplitMix64::new(
        seed.wrapping_add(game_number.wrapping_mul(0x9e3779b97f4a7c15)),
    );
    sm.next_u64()
}

pub type BotFactory = Arc<dyn Fn() -> std::io::Result<Box<dyn Bot>> + Send + Sync>;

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

#[derive(Clone, Debug)]
pub enum EntrantSchedule {
    Fixed(Vec<Entrant>),
    Pool(Vec<Entrant>),
}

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

#[derive(Clone)]
pub struct BatchSpec {
    pub games: u64,
    pub run_seed: u64,
    pub threads: Option<usize>,
    pub config: FormatConfig,
    pub caps: GameCaps,
    pub catalog: Arc<dyn CardCatalog>,
    pub deck_table: Vec<Vec<String>>,
    pub commander_table: Vec<Vec<String>>,
    pub companion_table: Vec<Option<String>>,
    pub entrants: EntrantSchedule,
}

pub fn run_batch(spec: BatchSpec, on_game: impl FnMut(GameRecord)) {
    run_batch_until(spec, &AtomicBool::new(false), on_game);
}

pub fn run_batch_until(spec: BatchSpec, stop: &AtomicBool, mut on_game: impl FnMut(GameRecord)) {
    run_batch_with_activity(spec, stop, false, |record, _| on_game(record));
}

pub fn run_batch_with_activity(
    spec: BatchSpec,
    stop: &AtomicBool,
    record_activity: bool,
    mut on_game: impl FnMut(GameRecord, Option<mtg_core::ActivityRecorder>),
) {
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

    let (tx, rx) = std::sync::mpsc::channel::<(GameRecord, Option<mtg_core::ActivityRecorder>)>();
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
                            attraction_lights: Vec::new(),
                        })
                        .collect();
                    let bots: Result<Vec<Box<dyn Bot>>, String> = pod
                        .iter()
                        .map(|e| {
                            (e.bot)()
                                .map_err(|err| format!("cannot start bot '{}': {err}", e.label))
                        })
                        .collect();

                    let options = GameOptions {
                        game_number: game_num,
                        deck_indices,
                        caps: spec.caps,
                        bot_names: Some(bot_names),
                        record_activity,
                    };

                    let result = match bots {
                        Ok(bots) => play_game_with_activity(
                            spec.config.clone(),
                            decks,
                            seed,
                            bots,
                            Arc::clone(&spec.catalog),
                            options,
                        ),
                        Err(error) => (GameRecord::not_started(seed, options, error), None),
                    };

                    if tx.send(result).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);

        for (record, activity) in rx {
            on_game(record, activity);
        }
    });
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
