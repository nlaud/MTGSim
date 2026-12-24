use crate::decision::{Decision, DecisionError, DecisionRequest, GameOver};
use crate::game::Game;
use crate::object::{Group, GroupId, ObjectKind, ObjectState, TargetChoice};
use crate::qty::Qty;
use crate::zone::ZoneId;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};

pub const SLOW_PATH_LIMIT: u64 = 1_000_000;

#[derive(Clone, Debug)]
pub struct PendingShortcut {
    pub proposer: usize,
    pub times: Qty,
    pub responders: Vec<usize>,
    pub shortened: bool,
    pub log_start: usize,
    pub resume: Option<DecisionRequest>,
}

#[derive(Clone, Debug)]
pub struct TrailEntry {
    pub turn: u32,
    pub state_hash_if_repeated: Option<u64>,
    pub seat: usize,
    pub decision: Decision,
}

#[derive(Clone, Debug, Default)]
pub struct LoopRecorder {
    pub recording: bool,
    pub start_index: usize,
    pub recorded: Vec<Decision>,
    pub start_groups: Vec<(GroupId, ObjectState)>,
}

fn group_states(game: &Game) -> Vec<(GroupId, ObjectState)> {
    let mut all: Vec<(GroupId, ObjectState)> = game
        .battlefield
        .groups
        .iter()
        .map(|g| (g.id, g.state.clone()))
        .collect();
    for p in &game.players {
        all.extend(p.hand.groups.iter().map(|g| (g.id, g.state.clone())));
        all.extend(
            p.graveyard
                .iter_top_to_bottom()
                .map(|g| (g.id, g.state.clone())),
        );
    }
    all.extend(
        game.phased_out
            .iter()
            .map(|p| (p.group.id, p.group.state.clone())),
    );
    all.extend(game.exile.groups.iter().map(|g| (g.id, g.state.clone())));
    all
}

fn map_groups(
    game: &Game,
    start_groups: &[(GroupId, ObjectState)],
) -> std::collections::HashMap<GroupId, GroupId> {
    let plain = |state: &ObjectState| {
        let mut s = state.clone();
        s.activations_this_turn.clear();
        s.triggers_this_turn.clear();
        s.loyalty_activated_this_turn = false;
        s.attacked_this_turn = false;
        s.crewed.clear();
        s.crewed_as.clear();
        s.saddled_as.clear();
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
        Decision::ChooseHandCards { choices } => Decision::ChooseHandCards {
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

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum LoopError {
    #[error("Iteration {iteration} became illegal: {reason}")]
    IllegalIteration { iteration: u64, reason: String },
    #[error("The shortcut is too long to run one iteration at a time ({0} iterations)")]
    TooLongToRunOneByOne(Qty),
}

type Key = (ZoneId, ObjectState);

fn zone_list(game: &Game) -> Vec<ZoneId> {
    let mut zones = vec![
        ZoneId::Battlefield,
        ZoneId::Stack,
        ZoneId::Exile,
        ZoneId::Command,
    ];
    for seat in 0..game.players.len() {
        zones.push(ZoneId::Hand(seat));
        zones.push(ZoneId::Graveyard(seat));
        zones.push(ZoneId::Library(seat));
    }
    zones
}

fn zone_groups(game: &Game, zone: ZoneId) -> &[Group] {
    match zone {
        ZoneId::Battlefield => &game.battlefield.groups,
        ZoneId::Stack => game.stack.iter_top_to_bottom().as_slice(),
        ZoneId::Exile => &game.exile.groups,
        ZoneId::Command => &game.command.groups,
        ZoneId::Hand(seat) => &game.players[seat].hand.groups,
        ZoneId::Graveyard(seat) => game.players[seat].graveyard.iter_top_to_bottom().as_slice(),
        ZoneId::Library(seat) => game.players[seat].library.iter_top_to_bottom().as_slice(),
    }
}

fn zone_groups_slice_mut(game: &mut Game, zone: ZoneId) -> &mut [Group] {
    match zone {
        ZoneId::Battlefield => &mut game.battlefield.groups,
        ZoneId::Stack => game.stack.iter_top_to_bottom_mut().into_slice(),
        ZoneId::Exile => &mut game.exile.groups,
        ZoneId::Command => &mut game.command.groups,
        ZoneId::Hand(seat) => &mut game.players[seat].hand.groups,
        ZoneId::Graveyard(seat) => game.players[seat]
            .graveyard
            .iter_top_to_bottom_mut()
            .into_slice(),
        ZoneId::Library(seat) => game.players[seat]
            .library
            .iter_top_to_bottom_mut()
            .into_slice(),
    }
}

fn retain_zone_groups(game: &mut Game, zone: ZoneId, keep: impl FnMut(&Group) -> bool) {
    match zone {
        ZoneId::Battlefield => game.battlefield.groups.retain(keep),
        ZoneId::Stack => game.stack.retain(keep),
        ZoneId::Exile => game.exile.groups.retain(keep),
        ZoneId::Command => game.command.groups.retain(keep),
        ZoneId::Hand(seat) => game.players[seat].hand.groups.retain(keep),
        ZoneId::Graveyard(seat) => game.players[seat].graveyard.retain(keep),
        ZoneId::Library(seat) => game.players[seat].library.retain(keep),
    }
}

type TurnCounts = BTreeMap<usize, u32>;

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

struct Census {
    life: Vec<Qty>,
    mana: Vec<[Qty; 6]>,
    turn_counters: Vec<(i64, i64)>,
    entries: HashMap<Key, Entry>,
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
        let mut entries: HashMap<Key, Entry> = HashMap::new();
        let mut ambiguous_keys: HashSet<Key> = HashSet::new();
        for zone in zone_list(game) {
            for g in zone_groups(game, zone) {
                let (state, acts, trigs) = normalize(&g.state);
                let key = (zone, state);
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
            let _ = write!(
                shape,
                "|{}{}{}{}{}",
                p.lost as u8,
                p.drew_from_empty as u8,
                p.casts_no_more_spells as u8,
                p.citys_blessing as u8,
                p.enduring_story as u8
            );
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

#[derive(Clone, Debug, PartialEq, Eq)]
struct Delta {
    life: Vec<Qty>,
    mana: Vec<[Qty; 6]>,
    turn_counters: Vec<(i64, i64)>,
    entries: HashMap<Key, (Qty, CountDelta, CountDelta)>,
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
    fn between(before: &Census, after: &Census) -> Self {
        let mut entries = HashMap::new();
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

fn delta_stays_non_negative(current: &Census, delta: &Delta, times: &Qty) -> bool {
    let life_ok = delta
        .life
        .iter()
        .enumerate()
        .all(|(i, d)| !d.is_negative() || (&current.life[i] + &(d * times)).is_positive());
    let mana_ok = delta.mana.iter().enumerate().all(|(i, ds)| {
        ds.iter()
            .enumerate()
            .all(|(c, d)| !d.is_negative() || !(&current.mana[i][c] + &(d * times)).is_negative())
    });
    let objects_ok = delta.entries.iter().all(|(key, (dq, _, _))| {
        current
            .entries
            .get(key)
            .is_some_and(|entry| !dq.is_negative() || !(&entry.qty + &(dq * times)).is_negative())
    });
    life_ok && mana_ok && objects_ok
}

fn apply_delta(game: &mut Game, delta: &Delta, times: &Qty) {
    for (i, d) in delta.life.iter().enumerate() {
        let change = d * times;
        game.players[i].life += &change;
        if !change.is_zero() {
            game.record_life_change(i, change);
        }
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
    for ((zone, state), (dq, da, dt)) in &delta.entries {
        let groups = zone_groups_slice_mut(game, *zone);
        let Some(g) = groups.iter_mut().find(|g| normalize(&g.state).0 == *state) else {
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
    for zone in zone_list(game) {
        retain_zone_groups(game, zone, |g| g.qty.is_positive());
    }
    game.bump_characteristics_generation();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AfterIteration {
    GameOver,
    GameGoesOn,
}

fn game_state_after(game: &Game) -> AfterIteration {
    if game.is_over() {
        AfterIteration::GameOver
    } else {
        AfterIteration::GameGoesOn
    }
}

fn replay_once(
    game: &mut Game,
    seq: &[Decision],
    start_groups: &[(GroupId, ObjectState)],
    iteration: u64,
) -> Result<AfterIteration, LoopError> {
    let map = map_groups(game, start_groups);
    for decision in seq {
        let decision = remap_decision(decision, &map);
        if game.is_over() {
            return Ok(AfterIteration::GameOver);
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
    if game.is_over() {
        return Ok(AfterIteration::GameOver);
    }
    game.advance();
    Ok(game_state_after(game))
}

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

    let c0 = Census::take(&game);
    if replay_once(&mut game, seq, start_groups, 1)? == AfterIteration::GameOver
        || *times == Qty::ONE
    {
        return Ok(game);
    }
    let c1 = Census::take(&game);
    if replay_once(&mut game, seq, start_groups, 2)? == AfterIteration::GameOver
        || *times == Qty::from(2)
    {
        return Ok(game);
    }
    let c2 = Census::take(&game);
    let remaining = times - &Qty::from(2);

    let same_shape = allow_fast_path
        && c1.shape == c2.shape
        && c1.entries.len() == c2.entries.len()
        && c1.entries.keys().all(|k| c2.entries.contains_key(k));
    if same_shape {
        let d1 = Delta::between(&c0, &c1);
        let d2 = Delta::between(&c1, &c2);
        let delta_ambiguous = d2
            .entries
            .keys()
            .any(|k| c1.ambiguous_keys.contains(k) || c2.ambiguous_keys.contains(k));
        if !delta_ambiguous && d1 == d2 && delta_stays_non_negative(&c2, &d2, &remaining) {
            apply_delta(&mut game, &d2, &remaining);
            return Ok(game);
        }
    }

    match remaining.to_i64() {
        Some(n) if n as u64 <= SLOW_PATH_LIMIT => {
            for i in 0..n as u64 {
                if replay_once(&mut game, seq, start_groups, 3 + i)? == AfterIteration::GameOver {
                    break;
                }
            }
            Ok(game)
        }
        _ => Err(LoopError::TooLongToRunOneByOne(times.clone())),
    }
}

impl Game {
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
                self.decision_log.truncate(pending.log_start);
                self.pending_request = pending.resume;
                return Err(e);
            }
        }
        self.shortcut_barred = pending.shortened;
        Ok(())
    }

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

    pub(crate) fn shortcut_after_concede(&mut self, seat: usize) {
        let Some(mut pending) = self.pending_shortcut.take() else {
            return;
        };
        if self.is_over() {
            return;
        }
        if pending.proposer == seat {
            self.pending_request = None;
            return;
        }
        if pending.responders.contains(&seat) {
            pending.responders.retain(|s| *s != seat);
            if self.continue_shortcut(pending).is_err() {
                self.pending_request = None;
            }
        } else {
            self.pending_shortcut = Some(pending);
        }
    }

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
        let seen = self
            .choice_trail
            .iter()
            .any(|e| e.turn == self.turn_number && e.seat == seat && e.decision == *decision);
        Some(TrailEntry {
            turn: self.turn_number,
            state_hash_if_repeated: seen.then(|| state_hash(self)),
            seat,
            decision: decision.clone(),
        })
    }

    /// Whether the same action in the same state was already taken by this player, with
    /// another player acting in between, and this player is the one who must choose
    /// differently (rule 733.3).
    fn repeats_fragmented_loop(&self, entry: &TrailEntry) -> bool {
        if entry.state_hash_if_repeated.is_none() {
            return false;
        }
        let Some(i) = self.choice_trail.iter().rposition(|e| {
            e.turn == entry.turn
                && e.state_hash_if_repeated == entry.state_hash_if_repeated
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

fn behavior_state(state: &ObjectState) -> ObjectState {
    let mut s = state.clone();
    for v in s
        .activations_this_turn
        .values_mut()
        .chain(s.triggers_this_turn.values_mut())
    {
        *v = (*v).min(1);
    }
    if let ObjectKind::Ability(ab) = &mut s.kind
        && let Some(snapshot) = ab.source_snapshot.as_mut()
    {
        snapshot.state = behavior_state(&snapshot.state);
    }
    s
}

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
            "|{}:{:?}:{}:{}:{}:{}:{}:{}:{}",
            p.life,
            p.mana_pool,
            p.lost,
            p.drew_from_empty,
            p.casts_no_more_spells,
            p.citys_blessing,
            p.enduring_story,
            p.spells_cast_this_turn,
            p.cards_drawn_this_turn
        );
    }
    for zone in zone_list(game) {
        let mut parts: Vec<String> = zone_groups(game, zone)
            .iter()
            .map(|g| {
                format!(
                    "{:?}x{}@{:?}",
                    behavior_state(&g.state),
                    g.qty,
                    g.timestamps
                )
            })
            .collect();
        if !zone.is_ordered() {
            parts.sort();
        }
        let _ = write!(text, "|{zone:?}:{}", parts.join(","));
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

#[derive(Clone, Debug, Default)]
pub struct MandatoryLoopDetector {
    seen: HashSet<u64>,
}

impl MandatoryLoopDetector {
    const WINDOW: usize = 100_000;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn record(&mut self, hash: u64) -> bool {
        if self.seen.len() >= Self::WINDOW {
            self.seen.clear();
        }
        !self.seen.insert(hash)
    }

    pub fn reset(&mut self) {
        self.seen.clear();
    }
}

impl Game {
    pub(crate) fn check_mandatory_loop(&mut self) -> bool {
        let hash = state_hash(self);
        if !self.loop_detector.record(hash) {
            return false;
        }
        let go = GameOver {
            winner: None,
            reason: "Game drawn: a mandatory loop repeated a game state (rule 104.4b).".to_string(),
        };
        self.end_game(go);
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
