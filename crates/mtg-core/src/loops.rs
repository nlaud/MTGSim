//! Shortcuts and loops (rules 733, 104.4b).
//!
//! - A player records the decisions of one iteration (`StartRecording`, `StopRecording`) and
//!   repeats them any number of times (`RepeatRecorded`), even 10^30.
//! - Fast path: run two iterations on clones. When the second one changes the state by exactly
//!   the counted amounts the first one did, and nothing else differs, the change times the
//!   remaining count is applied in one step. Otherwise the iterations run one by one, and the
//!   shortcut stops with a clear message when an iteration becomes illegal.
//! - A mandatory loop (a state that repeats through actions with no player choice) is a draw.

use crate::decision::{Decision, DecisionError, DecisionRequest, GameOver};
use crate::game::{Game, GameStage};
use crate::object::{Group, GroupId, ObjectKind, ObjectState, TargetChoice};
use crate::qty::Qty;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashSet};
use std::hash::{Hash, Hasher};

/// The most iterations the slow path runs one by one before it gives up.
pub const SLOW_PATH_LIMIT: u64 = 1_000_000;

/// A shortcut proposal that waits for the other players (rule 733.2).
#[derive(Clone, Debug)]
pub struct PendingShortcut {
    pub proposer: usize,
    pub times: Qty,
    /// The players who have not answered yet, in turn order.
    pub responders: Vec<usize>,
    pub shortened: bool,
    /// Where the proposal started in the decision log.
    pub log_start: usize,
    /// The question that comes back when the shortcut is dropped.
    pub resume: Option<DecisionRequest>,
}

/// An action taken in a state, for fragmented loops (rule 733.3).
#[derive(Clone, Debug)]
pub struct TrailEntry {
    pub turn: u32,
    /// The state, measured only once the same player repeats the same action.
    pub state: Option<u64>,
    pub seat: usize,
    pub decision: Decision,
}

/// The state of the decision recorder (rule 733).
#[derive(Clone, Debug, Default)]
pub struct LoopRecorder {
    /// Whether decisions are being recorded now.
    pub recording: bool,
    /// The index into the decision log where the recording started.
    pub start_index: usize,
    /// The last finished recording.
    pub recorded: Vec<Decision>,
    /// The groups of the game when the recording started. A repeat maps each of them to the
    /// group that looks the same now, because the objects of an iteration may get new group
    /// ids when they split or merge (rule 733).
    pub start_groups: Vec<(GroupId, ObjectState)>,
}

/// Every group in the game with its state, zone by zone.
fn group_states(game: &Game) -> Vec<(GroupId, ObjectState)> {
    let mut all: Vec<(GroupId, ObjectState)> = game
        .battlefield
        .groups
        .iter()
        .map(|g| (g.id, g.state.clone()))
        .collect();
    for p in &game.players {
        all.extend(p.hand.groups.iter().map(|g| (g.id, g.state.clone())));
        all.extend(p.graveyard.runs.iter().map(|g| (g.id, g.state.clone())));
    }
    all.extend(game.exile.groups.iter().map(|g| (g.id, g.state.clone())));
    all
}

/// Maps the groups of the recording start to the groups that are in the same state now.
fn map_groups(
    game: &Game,
    start_groups: &[(GroupId, ObjectState)],
) -> std::collections::HashMap<GroupId, GroupId> {
    // What a player did this turn does not tell objects apart.
    let plain = |state: &ObjectState| {
        let mut s = state.clone();
        s.activations_this_turn.clear();
        s.triggers_this_turn.clear();
        s.loyalty_activated_this_turn = false;
        s
    };
    let now: Vec<(GroupId, ObjectState)> = group_states(game)
        .into_iter()
        .map(|(id, s)| (id, plain(&s)))
        .collect();
    let mut used: HashSet<GroupId> = HashSet::new();
    let mut map = std::collections::HashMap::new();
    for (old_id, old_state) in start_groups {
        let old_state = plain(old_state);
        let same =
            |(id, state): &&(GroupId, ObjectState)| *state == old_state && !used.contains(id);
        let found = now
            .iter()
            .filter(same)
            .find(|(id, _)| id == old_id)
            .or_else(|| now.iter().find(same));
        if let Some((id, _)) = found {
            used.insert(*id);
            map.insert(*old_id, *id);
        }
    }
    map
}

/// The decision with its group ids replaced through `map`.
fn remap_decision(
    decision: &Decision,
    map: &std::collections::HashMap<GroupId, GroupId>,
) -> Decision {
    let id = |g: &GroupId| *map.get(g).unwrap_or(g);
    let target = |t: &TargetChoice| match t {
        TargetChoice::Object(g) => TargetChoice::Object(id(g)),
        other => *other,
    };
    match decision {
        Decision::CastSpell { group_id } => Decision::CastSpell {
            group_id: id(group_id),
        },
        Decision::PlayLand { group_id } => Decision::PlayLand {
            group_id: id(group_id),
        },
        Decision::TakeCompanion { group_id } => Decision::TakeCompanion {
            group_id: id(group_id),
        },
        Decision::Special { group_id, special } => Decision::Special {
            group_id: id(group_id),
            special: *special,
        },
        Decision::ActivateAbility {
            group_id,
            ability_index,
            qty,
            color_choices,
        } => Decision::ActivateAbility {
            group_id: id(group_id),
            ability_index: *ability_index,
            qty: qty.clone(),
            color_choices: color_choices.clone(),
        },
        Decision::ChooseTargets { targets } => Decision::ChooseTargets {
            targets: targets.iter().map(target).collect(),
        },
        Decision::ChooseSacrifice { choices } => Decision::ChooseSacrifice {
            choices: choices.iter().map(|(g, q)| (id(g), q.clone())).collect(),
        },
        Decision::ChooseCopy { choice } => Decision::ChooseCopy {
            choice: choice.as_ref().map(id),
        },
        Decision::ChooseLegend { keep } => Decision::ChooseLegend { keep: id(keep) },
        Decision::ChooseAttachment { target } => Decision::ChooseAttachment {
            target: target.as_ref().map(id),
        },
        Decision::ChooseAttackTarget { target } => Decision::ChooseAttackTarget {
            target: match target {
                crate::combat::AttackTarget::Player(seat) => {
                    crate::combat::AttackTarget::Player(*seat)
                }
                crate::combat::AttackTarget::Planeswalker(g) => {
                    crate::combat::AttackTarget::Planeswalker(id(g))
                }
                crate::combat::AttackTarget::Battle(g) => {
                    crate::combat::AttackTarget::Battle(id(g))
                }
            },
        },
        Decision::OrderLibraryCards { order } => Decision::OrderLibraryCards {
            order: order.iter().map(&id).collect(),
        },
        Decision::ChooseDungeon { card_id } => Decision::ChooseDungeon {
            card_id: card_id.clone(),
        },
        Decision::ChooseRoom { room } => Decision::ChooseRoom { room: *room },
        Decision::ChooseDamageSource { source } => {
            Decision::ChooseDamageSource { source: id(source) }
        }
        Decision::ChooseGraveyardCards { choices } => Decision::ChooseGraveyardCards {
            choices: choices.iter().map(id).collect(),
        },
        Decision::ChooseStickerTarget { target } => {
            Decision::ChooseStickerTarget { target: id(target) }
        }
        Decision::Discard { card_ids } => Decision::Discard {
            card_ids: card_ids.iter().map(id).collect(),
        },
        Decision::MulliganExileAndDraw { card_id } => Decision::MulliganExileAndDraw {
            card_id: id(card_id),
        },
        Decision::OpeningHandAction { card_id } => Decision::OpeningHandAction {
            card_id: card_id.as_ref().map(id),
        },
        other => other.clone(),
    }
}

/// Why a shortcut stopped.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LoopError {
    #[error("Iteration {iteration} became illegal: {reason}")]
    IllegalIteration { iteration: u64, reason: String },
    #[error("The shortcut is too long to run one iteration at a time ({0} iterations)")]
    TooLongToRunOneByOne(Qty),
}

// ---------------------------------------------------------------------------------------
// Census: the counted part of a game.
// ---------------------------------------------------------------------------------------

const ZONE_BATTLEFIELD: u8 = 0;
const ZONE_STACK: u8 = 1;
const ZONE_EXILE: u8 = 2;
const ZONE_COMMAND: u8 = 3;
const ZONE_HAND: u8 = 4;
const ZONE_GRAVEYARD: u8 = 5;
const ZONE_LIBRARY: u8 = 6;

/// Zone tag, seat and the Debug text of the object state, with the per-turn counters removed.
type Key = (u8, usize, String);

fn zone_list(game: &Game) -> Vec<(u8, usize)> {
    let mut zones = vec![
        (ZONE_BATTLEFIELD, 0),
        (ZONE_STACK, 0),
        (ZONE_EXILE, 0),
        (ZONE_COMMAND, 0),
    ];
    for seat in 0..game.players.len() {
        zones.push((ZONE_HAND, seat));
        zones.push((ZONE_GRAVEYARD, seat));
        zones.push((ZONE_LIBRARY, seat));
    }
    zones
}

fn zone_groups(game: &Game, tag: u8, seat: usize) -> &Vec<Group> {
    match tag {
        ZONE_BATTLEFIELD => &game.battlefield.groups,
        ZONE_STACK => &game.stack.runs,
        ZONE_EXILE => &game.exile.groups,
        ZONE_COMMAND => &game.command.groups,
        ZONE_HAND => &game.players[seat].hand.groups,
        ZONE_GRAVEYARD => &game.players[seat].graveyard.runs,
        _ => &game.players[seat].library.runs,
    }
}

fn zone_groups_mut(game: &mut Game, tag: u8, seat: usize) -> &mut Vec<Group> {
    match tag {
        ZONE_BATTLEFIELD => &mut game.battlefield.groups,
        ZONE_STACK => &mut game.stack.runs,
        ZONE_EXILE => &mut game.exile.groups,
        ZONE_COMMAND => &mut game.command.groups,
        ZONE_HAND => &mut game.players[seat].hand.groups,
        ZONE_GRAVEYARD => &mut game.players[seat].graveyard.runs,
        _ => &mut game.players[seat].library.runs,
    }
}

/// The per-turn counters of an object, which grow with every iteration.
type TurnCounts = BTreeMap<usize, u32>;

/// An object state with its per-turn counters taken out.
fn normalize(state: &ObjectState) -> (ObjectState, TurnCounts, TurnCounts) {
    let mut s = state.clone();
    let acts = std::mem::take(&mut s.activations_this_turn);
    let trigs = std::mem::take(&mut s.triggers_this_turn);
    (s, acts, trigs)
}

#[derive(Clone, Debug)]
struct Entry {
    qty: Qty,
    acts: TurnCounts,
    trigs: TurnCounts,
}

/// A snapshot of every counted quantity of a game, plus a text of everything else (the shape).
struct Census {
    life: Vec<Qty>,
    mana: Vec<[Qty; 6]>,
    turn_counters: Vec<(i64, i64)>,
    entries: BTreeMap<Key, Entry>,
    /// Object states present in more than one group within a zone.
    ambiguous_keys: HashSet<Key>,
    shape: String,
}

fn request_kind(req: &Option<DecisionRequest>) -> String {
    match req {
        None => "None".to_string(),
        Some(r) => format!("{r:?}")
            .chars()
            .take_while(|c| c.is_alphanumeric())
            .collect(),
    }
}

impl Census {
    fn take(game: &Game) -> Self {
        let mut entries: BTreeMap<Key, Entry> = BTreeMap::new();
        let mut ambiguous_keys: HashSet<Key> = HashSet::new();
        for (tag, seat) in zone_list(game) {
            for g in zone_groups(game, tag, seat) {
                let (state, acts, trigs) = normalize(&g.state);
                let key = (tag, seat, format!("{state:?}"));
                if entries.contains_key(&key) {
                    ambiguous_keys.insert(key);
                    continue;
                }
                entries.insert(
                    key,
                    Entry {
                        qty: g.qty.clone(),
                        acts,
                        trigs,
                    },
                );
            }
        }
        let mut shape = String::new();
        use std::fmt::Write;
        let _ = write!(
            shape,
            "{:?}|{:?}|{:?}|{}|{:?}|{}|{}|{}|{}|{}|{}|{}|{}",
            game.stage,
            game.phase,
            game.step,
            game.active_player,
            game.priority_player,
            game.consecutive_passes,
            request_kind(&game.pending_request),
            game.pending_triggers.len(),
            game.delayed_triggers.len(),
            game.granted_triggers.len(),
            game.continuous_effects.len(),
            game.replacement_effects.len(),
            game.pending_resolution.is_some() as u8 + 2 * game.pending_cast.is_some() as u8,
        );
        for p in &game.players {
            let _ = write!(shape, "|{}{}", p.lost as u8, p.drew_from_empty as u8);
        }
        Self {
            life: game.players.iter().map(|p| p.life.clone()).collect(),
            mana: game
                .players
                .iter()
                .map(|p| {
                    let m = &p.mana_pool;
                    [
                        m.white.clone(),
                        m.blue.clone(),
                        m.black.clone(),
                        m.red.clone(),
                        m.green.clone(),
                        m.colorless.clone(),
                    ]
                })
                .collect(),
            turn_counters: game
                .players
                .iter()
                .map(|p| {
                    (
                        p.spells_cast_this_turn as i64,
                        p.cards_drawn_this_turn as i64,
                    )
                })
                .collect(),
            entries,
            ambiguous_keys,
            shape,
        }
    }
}

type CountDelta = BTreeMap<usize, i64>;

/// What one iteration changes, in counted amounts.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Delta {
    life: Vec<Qty>,
    mana: Vec<[Qty; 6]>,
    turn_counters: Vec<(i64, i64)>,
    /// Quantity change and per-turn counter changes of every object state that changed.
    entries: BTreeMap<Key, (Qty, CountDelta, CountDelta)>,
}

fn count_diff(after: &TurnCounts, before: &TurnCounts) -> CountDelta {
    let mut out = BTreeMap::new();
    for k in after.keys().chain(before.keys()) {
        let d = *after.get(k).unwrap_or(&0) as i64 - *before.get(k).unwrap_or(&0) as i64;
        if d != 0 {
            out.insert(*k, d);
        }
    }
    out
}

impl Delta {
    /// `after - before`.
    fn between(before: &Census, after: &Census) -> Self {
        let mut entries = BTreeMap::new();
        let empty = Entry {
            qty: Qty::ZERO,
            acts: TurnCounts::new(),
            trigs: TurnCounts::new(),
        };
        for key in before.entries.keys().chain(after.entries.keys()) {
            let b = before.entries.get(key).unwrap_or(&empty);
            let a = after.entries.get(key).unwrap_or(&empty);
            let dq = &a.qty - &b.qty;
            let da = count_diff(&a.acts, &b.acts);
            let dt = count_diff(&a.trigs, &b.trigs);
            if !dq.is_zero() || !da.is_empty() || !dt.is_empty() {
                entries.insert(key.clone(), (dq, da, dt));
            }
        }
        Self {
            life: after
                .life
                .iter()
                .zip(&before.life)
                .map(|(a, b)| a - b)
                .collect(),
            mana: after
                .mana
                .iter()
                .zip(&before.mana)
                .map(|(a, b)| std::array::from_fn(|i| &a[i] - &b[i]))
                .collect(),
            turn_counters: after
                .turn_counters
                .iter()
                .zip(&before.turn_counters)
                .map(|(a, b)| (a.0 - b.0, a.1 - b.1))
                .collect(),
            entries,
        }
    }
}

fn saturating_add_count(base: u32, delta: i64, times: &Qty) -> u32 {
    let sum = &Qty::from(base) + &(&Qty::from(delta) * times);
    if sum.is_negative() {
        0
    } else {
        sum.to_i64()
            .map(|v| v.min(u32::MAX as i64) as u32)
            .unwrap_or(u32::MAX)
    }
}

fn saturating_add_usize(base: usize, delta: i64, times: &Qty) -> usize {
    let sum = &Qty::from(base) + &(&Qty::from(delta) * times);
    if sum.is_negative() {
        0
    } else {
        sum.to_usize().unwrap_or(usize::MAX)
    }
}

/// Applies `delta * times` to a game that already has the shape the delta was measured on.
/// Returns `false` (leaving the game untouched) when the result would leave the range the two
/// measured iterations prove legal, for example a quantity below zero or a player dying.
fn apply_delta(game: &mut Game, current: &Census, delta: &Delta, times: &Qty) -> bool {
    // Check first, so a refusal changes nothing.
    for (i, d) in delta.life.iter().enumerate() {
        if d.is_negative() && !(&current.life[i] + &(d * times)).is_positive() {
            return false;
        }
    }
    for (i, ds) in delta.mana.iter().enumerate() {
        for (c, d) in ds.iter().enumerate() {
            if d.is_negative() && (&current.mana[i][c] + &(d * times)).is_negative() {
                return false;
            }
        }
    }
    for (key, (dq, _, _)) in &delta.entries {
        let Some(entry) = current.entries.get(key) else {
            return false;
        };
        if dq.is_negative() && (&entry.qty + &(dq * times)).is_negative() {
            return false;
        }
    }

    for (i, d) in delta.life.iter().enumerate() {
        game.players[i].life += &(d * times);
    }
    for (i, ds) in delta.mana.iter().enumerate() {
        let pool = &mut game.players[i].mana_pool;
        pool.white += &(&ds[0] * times);
        pool.blue += &(&ds[1] * times);
        pool.black += &(&ds[2] * times);
        pool.red += &(&ds[3] * times);
        pool.green += &(&ds[4] * times);
        pool.colorless += &(&ds[5] * times);
    }
    for (i, (spells, draws)) in delta.turn_counters.iter().enumerate() {
        let p = &mut game.players[i];
        p.spells_cast_this_turn = saturating_add_usize(p.spells_cast_this_turn, *spells, times);
        p.cards_drawn_this_turn = saturating_add_usize(p.cards_drawn_this_turn, *draws, times);
    }
    for ((tag, seat, text), (dq, da, dt)) in &delta.entries {
        let groups = zone_groups_mut(game, *tag, *seat);
        let Some(g) = groups.iter_mut().find(|g| {
            let (s, _, _) = normalize(&g.state);
            format!("{s:?}") == *text
        }) else {
            continue;
        };
        g.qty += &(dq * times);
        for (k, d) in da {
            let slot = g.state.activations_this_turn.entry(*k).or_insert(0);
            *slot = saturating_add_count(*slot, *d, times);
        }
        for (k, d) in dt {
            let slot = g.state.triggers_this_turn.entry(*k).or_insert(0);
            *slot = saturating_add_count(*slot, *d, times);
        }
    }
    for (tag, seat) in zone_list(game) {
        zone_groups_mut(game, tag, seat).retain(|g| g.qty.is_positive());
    }
    game.bump_characteristics_generation();
    true
}

// ---------------------------------------------------------------------------------------
// Replaying a recording.
// ---------------------------------------------------------------------------------------

/// Plays the recorded decisions once. Returns `Ok(true)` when the game ended during them.
fn replay_once(
    game: &mut Game,
    seq: &[Decision],
    start_groups: &[(GroupId, ObjectState)],
    iteration: u64,
) -> Result<bool, LoopError> {
    // The objects of this iteration are the ones that look like the recorded ones did.
    let map = map_groups(game, start_groups);
    for decision in seq {
        let decision = remap_decision(decision, &map);
        if matches!(game.stage, GameStage::Over(_)) {
            return Ok(true);
        }
        if game.pending_request.is_none() {
            game.advance();
        }
        game.submit(decision)
            .map_err(|e| LoopError::IllegalIteration {
                iteration,
                reason: e.to_string(),
            })?;
    }
    if matches!(game.stage, GameStage::Over(_)) {
        return Ok(true);
    }
    // Reach the next decision, as the player would see it.
    game.advance();
    Ok(matches!(game.stage, GameStage::Over(_)))
}

/// Repeats the recorded decisions `times` times from the state of `start`.
/// Returns the game after all iterations (or after the game ended).
pub fn repeat_recorded(
    start: &Game,
    seq: &[Decision],
    start_groups: &[(GroupId, ObjectState)],
    times: &Qty,
    allow_fast_path: bool,
) -> Result<Game, LoopError> {
    let mut game = start.clone();
    if !times.is_positive() {
        return Ok(game);
    }

    // The first two iterations always run for real.
    let c0 = Census::take(&game);
    if replay_once(&mut game, seq, start_groups, 1)? || *times == Qty::ONE {
        return Ok(game);
    }
    let c1 = Census::take(&game);
    if replay_once(&mut game, seq, start_groups, 2)? || *times == Qty::from(2) {
        return Ok(game);
    }
    let c2 = Census::take(&game);
    let remaining = times - &Qty::from(2);

    let same_shape =
        allow_fast_path && c1.shape == c2.shape && c1.entries.keys().eq(c2.entries.keys());
    if same_shape {
        let d1 = Delta::between(&c0, &c1);
        let d2 = Delta::between(&c1, &c2);
        let delta_ambiguous = d2
            .entries
            .keys()
            .any(|k| c1.ambiguous_keys.contains(k) || c2.ambiguous_keys.contains(k));
        if !delta_ambiguous && d1 == d2 && apply_delta(&mut game, &c2, &d2, &remaining) {
            return Ok(game);
        }
    }

    // Slow path: one iteration at a time.
    match remaining.to_i64() {
        Some(n) if n as u64 <= SLOW_PATH_LIMIT => {
            for i in 0..n as u64 {
                if replay_once(&mut game, seq, start_groups, 3 + i)? {
                    break;
                }
            }
            Ok(game)
        }
        _ => Err(LoopError::TooLongToRunOneByOne(times.clone())),
    }
}

impl Game {
    /// `Decision::StartRecording`.
    pub(crate) fn start_recording(&mut self) -> Result<(), DecisionError> {
        if self.loop_recorder.recording {
            return Err(DecisionError::InvalidDecision(
                "Already recording".to_string(),
            ));
        }
        if self.pending_cast.is_some() || self.pending_resolution.is_some() {
            return Err(DecisionError::InvalidDecision(
                "Finish the action in progress before recording".to_string(),
            ));
        }
        self.decision_log.push(Decision::StartRecording);
        self.loop_recorder = LoopRecorder {
            recording: true,
            start_index: self.decision_log.len(),
            recorded: Vec::new(),
            start_groups: group_states(self),
        };
        Ok(())
    }

    /// `Decision::StopRecording`.
    pub(crate) fn stop_recording(&mut self) -> Result<(), DecisionError> {
        if !self.loop_recorder.recording {
            return Err(DecisionError::InvalidDecision("Not recording".to_string()));
        }
        if self.pending_cast.is_some() || self.pending_resolution.is_some() {
            return Err(DecisionError::InvalidDecision(
                "Finish the action in progress before stopping the recording".to_string(),
            ));
        }
        let start = self.loop_recorder.start_index.min(self.decision_log.len());
        let recorded = self.decision_log[start..].to_vec();
        if recorded.is_empty() {
            return Err(DecisionError::InvalidDecision(
                "Nothing was recorded".to_string(),
            ));
        }
        self.loop_recorder.recording = false;
        self.loop_recorder.recorded = recorded;
        self.decision_log.push(Decision::StopRecording);
        Ok(())
    }

    /// `Decision::RepeatRecorded`: proposes the shortcut to the other players (rule 733.2a).
    pub(crate) fn repeat_recorded(&mut self, times: Qty) -> Result<(), DecisionError> {
        if self.loop_recorder.recording {
            return Err(DecisionError::InvalidDecision(
                "Stop recording before repeating".to_string(),
            ));
        }
        if self.loop_recorder.recorded.is_empty() {
            return Err(DecisionError::InvalidDecision(
                "Nothing is recorded".to_string(),
            ));
        }
        if !times.is_positive() {
            return Err(DecisionError::InvalidDecision(
                "Repeat at least once".to_string(),
            ));
        }
        if self.pending_shortcut.is_some() {
            return Err(DecisionError::InvalidDecision(
                "A shortcut is already proposed".to_string(),
            ));
        }
        let proposer = self
            .pending_request
            .as_ref()
            .and_then(|r| r.seat())
            .or(self.priority_player)
            .unwrap_or(self.active_player);
        let n = self.players.len();
        // The proposer gets the error right away when the sequence is not legal (rule 733.2a).
        {
            let mut dry = self.clone();
            dry.pending_shortcut = None;
            let probe = if times > Qty::from(2) {
                Qty::from(2)
            } else {
                times.clone()
            };
            let log_len = dry.decision_log.len();
            dry.run_repeat(probe, true, log_len, None)?;
        }
        let responders: Vec<usize> = (1..n)
            .map(|k| (proposer + k) % n)
            .filter(|s| !self.players[*s].lost)
            .collect();
        if responders.is_empty() {
            return self.repeat_recorded_with(times, true);
        }
        let log_start = self.decision_log.len();
        self.decision_log.push(Decision::RepeatRecorded {
            times: times.clone(),
        });
        let first = responders[0];
        let resume = self.pending_request.clone();
        self.pending_request = Some(DecisionRequest::ShortcutProposal {
            seat: first,
            proposer,
            times: times.clone(),
            shortened: false,
        });
        self.pending_shortcut = Some(PendingShortcut {
            proposer,
            times,
            responders,
            shortened: false,
            log_start,
            resume,
        });
        Ok(())
    }

    /// `Decision::AcceptShortcut` and `Decision::ShortenShortcut` (rule 733.2b).
    pub(crate) fn answer_shortcut(&mut self, shorten: Option<Qty>) -> Result<(), DecisionError> {
        let Some(mut pending) = self.pending_shortcut.take() else {
            return Err(DecisionError::InvalidDecision(
                "No shortcut is proposed".to_string(),
            ));
        };
        if let Some(t) = &shorten {
            if t.is_negative() || *t >= pending.times {
                self.pending_shortcut = Some(pending);
                return Err(DecisionError::InvalidDecision(
                    "A shortened shortcut must repeat fewer times".to_string(),
                ));
            }
            pending.times = t.clone();
            pending.shortened = true;
            self.decision_log
                .push(Decision::ShortenShortcut { times: t.clone() });
        } else {
            self.decision_log.push(Decision::AcceptShortcut);
        }
        pending.responders.remove(0);
        self.continue_shortcut(pending)
    }

    /// Asks the next player, or takes the shortcut once everyone answered (rule 733.2c).
    fn continue_shortcut(&mut self, pending: PendingShortcut) -> Result<(), DecisionError> {
        if let Some(&next) = pending.responders.first() {
            self.pending_request = Some(DecisionRequest::ShortcutProposal {
                seat: next,
                proposer: pending.proposer,
                times: pending.times.clone(),
                shortened: pending.shortened,
            });
            self.pending_shortcut = Some(pending);
            return Ok(());
        }
        self.pending_request = None;
        if pending.times.is_positive() {
            let log_len = self.decision_log.len();
            if let Err(e) = self.run_repeat(pending.times.clone(), true, log_len, None) {
                // The shortcut is not legal after all: it is dropped as if never proposed.
                self.decision_log.truncate(pending.log_start);
                self.pending_request = pending.resume;
                return Err(e);
            }
        }
        self.shortcut_barred = pending.shortened;
        Ok(())
    }

    /// Plays a decision of a saved replay. A replay saved before shortcuts were proposed has
    /// a repeat with no answer after it: every other player accepts it.
    pub fn submit_replayed(&mut self, decision: Decision) -> Result<(), DecisionError> {
        while self.pending_shortcut.is_some()
            && !matches!(
                decision,
                Decision::AcceptShortcut
                    | Decision::ShortenShortcut { .. }
                    | Decision::Concede { .. }
            )
        {
            self.submit(Decision::AcceptShortcut)?;
            self.advance();
        }
        self.submit(decision)
    }

    /// A player who conceded no longer answers; a conceding proposer drops the proposal.
    pub(crate) fn shortcut_after_concede(&mut self, seat: usize) {
        let Some(mut pending) = self.pending_shortcut.take() else {
            return;
        };
        if matches!(self.stage, GameStage::Over(_)) {
            return;
        }
        if pending.proposer == seat {
            self.pending_request = None;
            return;
        }
        if pending.responders.contains(&seat) {
            pending.responders.retain(|s| *s != seat);
            // The table changed, so the recording may no longer fit: the shortcut is dropped.
            if self.continue_shortcut(pending).is_err() {
                self.pending_request = None;
            }
        } else {
            self.pending_shortcut = Some(pending);
        }
    }

    /// Rules that limit what may be decided now (rules 733.2c and 733.3).
    pub(crate) fn check_shortcut_rules(
        &self,
        decision: &Decision,
        trail: Option<&TrailEntry>,
    ) -> Result<(), DecisionError> {
        if self.pending_shortcut.is_some()
            && !matches!(
                decision,
                Decision::AcceptShortcut
                    | Decision::ShortenShortcut { .. }
                    | Decision::Concede { .. }
            )
        {
            return Err(DecisionError::InvalidDecision(
                "Answer the proposed shortcut first".to_string(),
            ));
        }
        if self.shortcut_barred && matches!(decision, Decision::RepeatRecorded { .. }) {
            return Err(DecisionError::InvalidDecision(
                "The shortcut was shortened: make a different choice".to_string(),
            ));
        }
        if let Some(entry) = trail
            && self.repeats_fragmented_loop(entry)
        {
            return Err(DecisionError::InvalidDecision(
                "That choice would repeat a loop of independent actions: choose differently"
                    .to_string(),
            ));
        }
        Ok(())
    }

    /// The trail entry of an action that can be part of a fragmented loop.
    pub(crate) fn trail_entry_for(&self, decision: &Decision) -> Option<TrailEntry> {
        if self.players.len() < 2
            || !matches!(
                decision,
                Decision::ActivateAbility { .. } | Decision::CastSpell { .. }
            )
        {
            return None;
        }
        let seat = self.pending_request.as_ref().and_then(|r| r.seat())?;
        // The state is measured only when this player already took this action this turn.
        let seen = self
            .choice_trail
            .iter()
            .any(|e| e.turn == self.turn_number && e.seat == seat && e.decision == *decision);
        Some(TrailEntry {
            turn: self.turn_number,
            state: seen.then(|| state_hash(self)),
            seat,
            decision: decision.clone(),
        })
    }

    /// Whether the same action in the same state was already taken by this player, with
    /// another player acting in between, and this player is the one who must choose
    /// differently (rule 733.3).
    fn repeats_fragmented_loop(&self, entry: &TrailEntry) -> bool {
        if entry.state.is_none() {
            return false;
        }
        let Some(i) = self.choice_trail.iter().rposition(|e| {
            e.turn == entry.turn
                && e.state == entry.state
                && e.seat == entry.seat
                && e.decision == entry.decision
        }) else {
            return false;
        };
        let involved: Vec<usize> = self.choice_trail[i..].iter().map(|e| e.seat).collect();
        if involved.iter().all(|s| *s == entry.seat) {
            return false;
        }
        let n = self.players.len();
        (0..n)
            .map(|k| (self.active_player + k) % n)
            .find(|s| involved.contains(s))
            == Some(entry.seat)
    }

    pub(crate) fn push_trail(&mut self, entry: TrailEntry) {
        if self
            .choice_trail
            .first()
            .is_some_and(|e| e.turn != entry.turn)
        {
            self.choice_trail.clear();
        }
        if self.choice_trail.len() >= 256 {
            self.choice_trail.remove(0);
        }
        self.choice_trail.push(entry);
    }

    /// Repeats the recording, with or without the fast path (tests compare both).
    pub fn repeat_recorded_with(
        &mut self,
        times: Qty,
        allow_fast_path: bool,
    ) -> Result<(), DecisionError> {
        if self.loop_recorder.recording {
            return Err(DecisionError::InvalidDecision(
                "Stop recording before repeating".to_string(),
            ));
        }
        if self.loop_recorder.recorded.is_empty() {
            return Err(DecisionError::InvalidDecision(
                "Nothing is recorded".to_string(),
            ));
        }
        if !times.is_positive() {
            return Err(DecisionError::InvalidDecision(
                "Repeat at least once".to_string(),
            ));
        }
        let log_len = self.decision_log.len();
        self.run_repeat(times.clone(), allow_fast_path, log_len, Some(times))
    }

    /// Runs the recorded sequence. `log_entry` is logged afterwards (none when the proposal
    /// was already logged).
    fn run_repeat(
        &mut self,
        times: Qty,
        allow_fast_path: bool,
        log_len: usize,
        log_entry: Option<Qty>,
    ) -> Result<(), DecisionError> {
        let seq = self.loop_recorder.recorded.clone();
        let events_len = self.log_events.len();
        let mut result = repeat_recorded(
            self,
            &seq,
            &self.loop_recorder.start_groups,
            &times,
            allow_fast_path,
        )
        .map_err(|e| DecisionError::InvalidDecision(e.to_string()))?;
        result.decision_log.truncate(log_len);
        if let Some(t) = log_entry {
            result
                .decision_log
                .push(Decision::RepeatRecorded { times: t });
        }
        result.log_events.truncate(events_len);
        result.loop_recorder = self.loop_recorder.clone();
        result.loop_detector.reset();
        *self = result;
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------
// Mandatory loops (rule 104.4b).
// ---------------------------------------------------------------------------------------

/// Replaces the numbers that name objects by their order of appearance, so the same state
/// reached through different fresh ids has the same text.
fn canonical(text: &str) -> String {
    const PREFIXES: [&str; 3] = ["GroupId(", "EffectId(", "timestamp: "];
    let mut out = String::with_capacity(text.len());
    let mut maps: Vec<BTreeMap<String, usize>> = vec![BTreeMap::new(); PREFIXES.len()];
    let mut rest = text;
    'outer: while !rest.is_empty() {
        for (i, prefix) in PREFIXES.iter().enumerate() {
            if let Some(after) = rest.strip_prefix(prefix) {
                let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
                if !digits.is_empty() {
                    let next = maps[i].len();
                    let n = *maps[i].entry(digits.clone()).or_insert(next);
                    out.push_str(prefix);
                    out.push_str(&format!("#{n}"));
                    rest = &after[digits.len()..];
                    continue 'outer;
                }
            }
        }
        let ch = rest.chars().next().unwrap_or(' ');
        out.push(ch);
        rest = &rest[ch.len_utf8()..];
    }
    out
}

/// The state as it matters for what happens next: the per-turn counters only decide whether
/// an ability was used this turn (a limit of once each turn), so they count as zero or one.
fn behavior_state(state: &ObjectState) -> ObjectState {
    let mut s = state.clone();
    for v in s
        .activations_this_turn
        .values_mut()
        .chain(s.triggers_this_turn.values_mut())
    {
        *v = (*v).min(1);
    }
    // An ability on the stack carries the state of its source, with the same counters.
    if let ObjectKind::Ability(ab) = &mut s.kind
        && let Some(snapshot) = ab.source_snapshot.as_mut()
    {
        snapshot.state = behavior_state(&snapshot.state);
    }
    s
}

/// A hash of everything that decides what the game does next, for mandatory loop detection.
pub fn state_hash(game: &Game) -> u64 {
    use std::fmt::Write;
    let mut text = String::new();
    let _ = write!(
        text,
        "{:?}|{:?}|{:?}|{}|{}|{:?}|{}",
        game.stage,
        game.phase,
        game.step,
        game.turn_number,
        game.active_player,
        game.priority_player,
        game.consecutive_passes,
    );
    for p in &game.players {
        let _ = write!(
            text,
            "|{}:{:?}:{}:{}:{}:{}",
            p.life,
            p.mana_pool,
            p.lost,
            p.drew_from_empty,
            p.spells_cast_this_turn,
            p.cards_drawn_this_turn
        );
    }
    for (tag, seat) in zone_list(game) {
        let mut parts: Vec<String> = zone_groups(game, tag, seat)
            .iter()
            .map(|g| format!("{:?}x{}", behavior_state(&g.state), g.qty))
            .collect();
        if tag != ZONE_STACK && tag != ZONE_LIBRARY && tag != ZONE_GRAVEYARD {
            parts.sort();
        }
        let _ = write!(text, "|{tag}:{seat}:{}", parts.join(","));
    }
    let _ = write!(
        text,
        "|{:?}|{:?}|{:?}|{:?}|{:?}",
        game.delayed_triggers,
        game.granted_triggers,
        game.continuous_effects,
        game.replacement_effects,
        game.pending_triggers.len(),
    );
    let text = canonical(&text);
    let mut hasher = DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// Remembers the states reached since the last player choice.
#[derive(Clone, Debug, Default)]
pub struct MandatoryLoopDetector {
    seen: HashSet<u64>,
}

impl MandatoryLoopDetector {
    const WINDOW: usize = 100_000;

    pub fn new() -> Self {
        Self::default()
    }

    /// Notes a state. Returns `true` when this state was already reached since the last choice.
    pub fn record(&mut self, hash: u64) -> bool {
        if self.seen.len() >= Self::WINDOW {
            self.seen.clear();
        }
        !self.seen.insert(hash)
    }

    /// A player made a choice, so earlier states cannot start a mandatory loop.
    pub fn reset(&mut self) {
        self.seen.clear();
    }
}

impl Game {
    /// Called after an object resolved. When the game has returned to a state it was in since
    /// the last player choice, nothing can change any more and the game is a draw (104.4b).
    pub(crate) fn check_mandatory_loop(&mut self) -> bool {
        let hash = state_hash(self);
        if !self.loop_detector.record(hash) {
            return false;
        }
        let go = GameOver {
            winner: None,
            reason: "Game drawn: a mandatory loop repeated a game state (rule 104.4b).".to_string(),
        };
        self.stage = GameStage::Over(go.clone());
        self.pending_request = Some(DecisionRequest::GameOver(go));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_renumbers_ids_by_first_appearance() {
        let a = canonical("x GroupId(40) y GroupId(41) GroupId(40)");
        let b = canonical("x GroupId(7) y GroupId(9) GroupId(7)");
        assert_eq!(a, b);
        assert_ne!(a, canonical("x GroupId(7) y GroupId(7) GroupId(9)"));
    }

    #[test]
    fn detector_sees_a_repeat_until_reset() {
        let mut d = MandatoryLoopDetector::new();
        assert!(!d.record(1));
        assert!(!d.record(2));
        assert!(d.record(1));
        d.reset();
        assert!(!d.record(1));
    }

    #[test]
    fn saturating_counts_do_not_wrap() {
        let huge: Qty = "1000000000000000000000000000000".parse().unwrap();
        assert_eq!(saturating_add_count(1, 1, &huge), u32::MAX);
        assert_eq!(saturating_add_count(5, 2, &Qty::from(3)), 11);
    }
}
