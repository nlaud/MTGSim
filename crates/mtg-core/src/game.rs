use crate::catalog::CardCatalog;
use crate::decision::{Decision, DecisionError, DecisionRequest, GameOver};
use crate::object::{Group, GroupId, ObjectKind, ObjectState, PlayerId};
use crate::qty::Qty;
use crate::replay::{FormatConfig, ReplayFile};
use crate::rng::Rng;
use crate::turn::{Phase, Step};
use crate::view::{FullView, GroupView, PlayerFullView, PlayerSeatView, SeatView};
use crate::zone::{LkiStore, OrderedZone, UnorderedZone, ZoneId};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameStage {
    Mulligan,
    Play,
    Over(GameOver),
}

/// A player's state in the game.
#[derive(Clone, Debug)]
pub struct PlayerState {
    pub seat: usize,
    pub life: Qty,
    pub hand: UnorderedZone,
    pub library: OrderedZone,
    pub graveyard: OrderedZone,
    pub drew_from_empty: bool,
    pub lost: bool,
    pub mulligan_count: u32,
    pub declared_keep: bool,
    pub bottom_done: bool,
}

impl PlayerState {
    pub fn new(seat: usize, starting_life: Qty) -> Self {
        Self {
            seat,
            life: starting_life,
            hand: UnorderedZone::new(),
            library: OrderedZone::new(),
            graveyard: OrderedZone::new(),
            drew_from_empty: false,
            lost: false,
            mulligan_count: 0,
            declared_keep: false,
            bottom_done: false,
        }
    }
}

/// Main game engine struct for rules, state, decisions and views.
pub struct Game {
    pub config: FormatConfig,
    pub decks: Vec<Vec<String>>,
    pub seed: u64,
    pub rng: Rng,
    pub catalog: Arc<dyn CardCatalog>,
    pub next_group_id: u64,

    pub players: Vec<PlayerState>,
    pub battlefield: UnorderedZone,
    pub stack: OrderedZone,
    pub exile: UnorderedZone,
    pub command: UnorderedZone,
    pub lki: LkiStore,

    pub starting_player: usize,
    pub active_player: usize,
    pub priority_player: Option<usize>,
    pub turn_number: u32,
    pub phase: Phase,
    pub step: Step,
    pub consecutive_passes: usize,
    pub lands_played_this_turn: usize,
    pub has_drawn_this_turn: bool,
    pub has_discarded_in_cleanup: bool,

    pub stage: GameStage,
    pub decision_log: Vec<Decision>,
    pub pending_request: Option<DecisionRequest>,
}

impl Game {
    pub fn new(
        config: FormatConfig,
        decks: Vec<Vec<String>>,
        seed: u64,
        catalog: Arc<dyn CardCatalog>,
    ) -> Result<Self, DecisionError> {
        let player_count = config.player_count;
        if decks.len() != player_count || player_count == 0 {
            return Err(DecisionError::InvalidDecision(
                "Deck count does not match player count".to_string(),
            ));
        }

        let mut rng = Rng::seed_from_u64(seed);
        let starting_player = rng.next_bounded(player_count as u64) as usize;

        let mut players = Vec::with_capacity(player_count);
        let mut next_group_id = 1u64;

        for (seat, deck) in decks.iter().enumerate() {
            let mut player = PlayerState::new(seat, config.starting_life.clone());

            // Count the deck by card, then shuffle the multiset (exact uniform permutation).
            let mut counted: Vec<(ObjectState, Qty)> = Vec::new();
            for card_id in deck {
                let state = ObjectState::new_card(card_id.clone(), PlayerId(seat));
                if let Some(entry) = counted.iter_mut().find(|(s, _)| *s == state) {
                    entry.1 += &Qty::ONE;
                } else {
                    counted.push((state, Qty::ONE));
                }
            }
            for (state, qty) in rng.shuffle_multiset(counted) {
                let gid = GroupId(next_group_id);
                next_group_id += 1;
                player.library.push_bottom(Group::new(gid, state, qty));
            }

            players.push(player);
        }

        let mut game = Self {
            config,
            decks,
            seed,
            rng,
            catalog,
            next_group_id,
            players,
            battlefield: UnorderedZone::new(),
            stack: OrderedZone::new(),
            exile: UnorderedZone::new(),
            command: UnorderedZone::new(),
            lki: LkiStore::new(),
            starting_player,
            active_player: starting_player,
            priority_player: None,
            turn_number: 1,
            phase: Phase::Beginning,
            step: Step::Untap,
            consecutive_passes: 0,
            lands_played_this_turn: 0,
            has_drawn_this_turn: false,
            has_discarded_in_cleanup: false,
            stage: GameStage::Mulligan,
            decision_log: Vec::new(),
            pending_request: None,
        };

        // Draw opening hands
        for seat in 0..player_count {
            game.draw_cards(seat, game.config.starting_hand_size);
        }

        Ok(game)
    }

    pub fn gen_group_id(&mut self) -> GroupId {
        let gid = GroupId(self.next_group_id);
        self.next_group_id += 1;
        gid
    }

    /// Draws `count` cards for player `seat`.
    pub fn draw_cards(&mut self, seat: usize, count: usize) {
        let mut next_counter = self.next_group_id;
        let drawn = self.players[seat].library.pop_top(count, || {
            let id = GroupId(next_counter);
            next_counter += 1;
            id
        });
        self.next_group_id = next_counter;

        let total_drawn = drawn.iter().fold(Qty::ZERO, |acc, g| acc + &g.qty);
        if total_drawn < Qty::from(count) {
            // Rule 704.5b: Attempted to draw from empty library
            self.players[seat].drew_from_empty = true;
        }

        for group in drawn {
            let gid = self.gen_group_id();
            self.players[seat]
                .hand
                .insert(group.state, group.qty, false, gid);
        }
    }

    /// State-based actions check (rule 704).
    pub fn check_state_based_actions(&mut self) -> Option<GameOver> {
        let player_count = self.players.len();

        // Rule 704.5a: Life <= 0
        // Rule 704.5b: Drew from empty library
        let mut newly_lost = Vec::new();
        for player in &mut self.players {
            if !player.lost && (player.life <= Qty::ZERO || player.drew_from_empty) {
                player.lost = true;
                newly_lost.push(player.seat);
            }
        }

        // Rule 800.4a: a player who left the game takes their objects with them.
        for seat in newly_lost {
            let player = &mut self.players[seat];
            player.hand.groups.clear();
            player.library.runs.clear();
            player.graveyard.runs.clear();
            let owner = PlayerId(seat);
            self.battlefield.groups.retain(|g| g.state.owner != owner);
            self.exile.groups.retain(|g| g.state.owner != owner);
            self.command.groups.retain(|g| g.state.owner != owner);
            self.stack.runs.retain(|g| g.state.owner != owner);
        }

        // Rule 111.7 and 704.5d: Tokens in zones other than battlefield cease to exist
        for player in &mut self.players {
            player
                .hand
                .groups
                .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
            player
                .library
                .runs
                .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
            player
                .graveyard
                .runs
                .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
        }
        self.exile
            .groups
            .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
        self.command
            .groups
            .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));
        self.stack
            .runs
            .retain(|g| !matches!(g.state.kind, ObjectKind::Token(_)));

        // Check victory / loss condition
        let alive: Vec<usize> = self
            .players
            .iter()
            .enumerate()
            .filter(|(_, p)| !p.lost)
            .map(|(i, _)| i)
            .collect();

        if alive.len() == 1 && player_count > 1 {
            let winner = alive[0];
            Some(GameOver {
                winner: Some(winner),
                reason: format!("Seat {winner} won: all other players lost."),
            })
        } else if alive.is_empty() {
            Some(GameOver {
                winner: None,
                reason: "Game drawn: all players lost simultaneously.".to_string(),
            })
        } else {
            None
        }
    }

    /// Advances the engine until a player decision is required or game is over.
    pub fn advance(&mut self) -> DecisionRequest {
        if let GameStage::Over(ref go) = self.stage {
            let req = DecisionRequest::GameOver(go.clone());
            self.pending_request = Some(req.clone());
            return req;
        }

        // Run state-based actions
        if let Some(go) = self.check_state_based_actions() {
            self.stage = GameStage::Over(go.clone());
            let req = DecisionRequest::GameOver(go);
            self.pending_request = Some(req.clone());
            return req;
        }

        let player_count = self.players.len();

        // 1. Mulligan phase handling (rule 103.5)
        if self.stage == GameStage::Mulligan {
            // First check if any player needs to declare Keep or Mulligan
            for i in 0..player_count {
                let seat = (self.starting_player + i) % player_count;
                if !self.players[seat].lost && !self.players[seat].declared_keep {
                    let req = DecisionRequest::Mulligan {
                        seat,
                        mulligan_count: self.players[seat].mulligan_count,
                    };
                    self.pending_request = Some(req.clone());
                    return req;
                }
            }

            // All players declared keep. Check if anyone owes cards to the bottom (London mulligan)
            for i in 0..player_count {
                let seat = (self.starting_player + i) % player_count;
                let owed = self.mulligans_owed(seat);

                if !self.players[seat].lost && owed > 0 && !self.players[seat].bottom_done {
                    let cards = self.players[seat]
                        .hand
                        .groups
                        .iter()
                        .map(|g| g.id)
                        .collect();
                    let req = DecisionRequest::LondonMulliganBottom {
                        seat,
                        count: owed,
                        cards,
                    };
                    self.pending_request = Some(req.clone());
                    return req;
                }
            }

            // Mulligan phase complete! Transition to Turn 1
            self.stage = GameStage::Play;
            self.turn_number = 1;
            self.active_player = self.starting_player;
            self.step = Step::Untap;
            self.phase = Phase::Beginning;
            self.lands_played_this_turn = 0;
            self.has_drawn_this_turn = false;
            self.has_discarded_in_cleanup = false;
            self.consecutive_passes = 0;
            self.priority_player = None;
        }

        // 2. Turn structure and Priority loop (rules 500-514, 117)
        loop {
            // A player who lost cannot act: skip to cleanup, which passes the turn on.
            if self.players[self.active_player].lost && self.step != Step::Cleanup {
                self.step = Step::Cleanup;
                self.phase = Phase::Ending;
                self.priority_player = None;
                self.consecutive_passes = 0;
            } else if let Some(p) = self.priority_player
                && self.players[p].lost
            {
                self.priority_player = Some(self.active_player);
                self.consecutive_passes = 0;
            }
            match self.step {
                Step::Untap => {
                    // Rule 502.2: Active player untaps permanents they control
                    let active = PlayerId(self.active_player);
                    for group in &mut self.battlefield.groups {
                        if group.state.controller == active {
                            group.state.tapped = false;
                            group.state.summoning_sick = false;
                        }
                    }
                    // Rule 502.3: No priority in untap step
                    self.step = Step::Upkeep;
                    self.phase = Phase::Beginning;
                    self.priority_player = Some(self.active_player);
                    self.consecutive_passes = 0;
                    continue;
                }
                Step::Upkeep => {
                    let seat = self.priority_player.unwrap_or(self.active_player);
                    let req = DecisionRequest::Priority {
                        seat,
                        can_play_land: false,
                        legal_lands: Vec::new(),
                    };
                    self.pending_request = Some(req.clone());
                    return req;
                }
                Step::Draw => {
                    // Rule 103.8a: First player skips draw on turn 1 in 2-player game
                    let skips_draw = self.turn_number == 1
                        && self.active_player == self.starting_player
                        && player_count == 2;

                    if !skips_draw && !self.has_drawn_this_turn {
                        self.draw_cards(self.active_player, 1);
                        self.has_drawn_this_turn = true;
                    }

                    if let Some(go) = self.check_state_based_actions() {
                        self.stage = GameStage::Over(go.clone());
                        let req = DecisionRequest::GameOver(go);
                        self.pending_request = Some(req.clone());
                        return req;
                    }

                    let seat = self.priority_player.unwrap_or(self.active_player);
                    let req = DecisionRequest::Priority {
                        seat,
                        can_play_land: false,
                        legal_lands: Vec::new(),
                    };
                    self.pending_request = Some(req.clone());
                    return req;
                }
                Step::PreCombatMain | Step::PostCombatMain => {
                    let seat = self.priority_player.unwrap_or(self.active_player);
                    let is_active = seat == self.active_player;
                    let stack_empty = self.stack.runs.is_empty();
                    let lands_left = self.lands_played_this_turn < 1;

                    let legal_lands: Vec<GroupId> = if is_active && stack_empty && lands_left {
                        self.players[seat]
                            .hand
                            .groups
                            .iter()
                            .filter(|g| {
                                if let ObjectKind::Card(ref cid) = g.state.kind {
                                    self.catalog.get(cid).map(|d| d.is_land()).unwrap_or(false)
                                } else {
                                    false
                                }
                            })
                            .map(|g| g.id)
                            .collect()
                    } else {
                        Vec::new()
                    };

                    let can_play_land = !legal_lands.is_empty();
                    let req = DecisionRequest::Priority {
                        seat,
                        can_play_land,
                        legal_lands,
                    };
                    self.pending_request = Some(req.clone());
                    return req;
                }
                Step::BeginningOfCombat
                | Step::DeclareAttackers
                | Step::DeclareBlockers
                | Step::CombatDamage
                | Step::EndOfCombat
                | Step::EndStep => {
                    let seat = self.priority_player.unwrap_or(self.active_player);
                    let req = DecisionRequest::Priority {
                        seat,
                        can_play_land: false,
                        legal_lands: Vec::new(),
                    };
                    self.pending_request = Some(req.clone());
                    return req;
                }
                Step::Cleanup => {
                    // Rule 514.1: Hand size check
                    let hand_count = self.players[self.active_player]
                        .hand
                        .total_count()
                        .to_usize()
                        .unwrap_or(0);

                    if hand_count > self.config.max_hand_size && !self.has_discarded_in_cleanup {
                        let excess = hand_count - self.config.max_hand_size;
                        let cards = self.players[self.active_player]
                            .hand
                            .groups
                            .iter()
                            .map(|g| g.id)
                            .collect();
                        let req = DecisionRequest::DiscardToHandSize {
                            seat: self.active_player,
                            count: excess,
                            cards,
                        };
                        self.pending_request = Some(req.clone());
                        return req;
                    }

                    // Turn ends! Reset per-turn state and proceed to next player's turn
                    self.has_discarded_in_cleanup = false;
                    self.has_drawn_this_turn = false;
                    self.lands_played_this_turn = 0;
                    self.consecutive_passes = 0;
                    self.priority_player = None;

                    let previous = self.active_player;
                    self.active_player = self.next_alive(previous);
                    if self.active_player <= previous {
                        self.turn_number += 1;
                    }
                    self.step = Step::Untap;
                    self.phase = Phase::Beginning;
                    continue;
                }
            }
        }
    }

    /// The next seat after `seat` in turn order that has not lost.
    pub fn next_alive(&self, seat: usize) -> usize {
        let n = self.players.len();
        (1..=n)
            .map(|step| (seat + step) % n)
            .find(|s| !self.players[*s].lost)
            .unwrap_or(seat)
    }

    /// How many cards a seat must put on the bottom after mulligans (rules 103.5 and 103.5c).
    fn mulligans_owed(&self, seat: usize) -> usize {
        let taken = self.players[seat].mulligan_count as usize;
        let owed = if self.players.len() >= 3 {
            taken.saturating_sub(1)
        } else {
            taken
        };
        let hand = self.players[seat]
            .hand
            .total_count()
            .to_usize()
            .unwrap_or(0);
        owed.min(hand)
    }

    /// Pins one member of a group in a zone so it never merges (O(1) in the group's size).
    ///
    /// Returns the id of the pinned single-member group. Pinning is bookkeeping for references
    /// and is not a decision, so it is not logged.
    pub fn pin(&mut self, zone: ZoneId, group_id: GroupId) -> Option<GroupId> {
        let new_id = self.gen_group_id();
        let pinned = match zone {
            ZoneId::Battlefield => self.battlefield.pin(group_id, new_id),
            ZoneId::Exile => self.exile.pin(group_id, new_id),
            ZoneId::Command => self.command.pin(group_id, new_id),
            ZoneId::Hand(s) => self.players.get_mut(s)?.hand.pin(group_id, new_id),
            _ => None,
        };
        if pinned.is_none() {
            self.next_group_id -= 1;
        }
        pinned
    }

    /// Checks that `ids` are picks from `allowed` that the hand of `seat` can supply.
    fn validate_hand_picks(
        &self,
        seat: usize,
        ids: &[GroupId],
        allowed: &[GroupId],
        expected: usize,
    ) -> Result<(), DecisionError> {
        if ids.len() != expected {
            return Err(DecisionError::InvalidDecision(format!(
                "Expected {expected} cards, got {}",
                ids.len()
            )));
        }
        let mut wanted: std::collections::BTreeMap<GroupId, usize> =
            std::collections::BTreeMap::new();
        for id in ids {
            if !allowed.contains(id) {
                return Err(DecisionError::ObjectNotFound(id.0));
            }
            *wanted.entry(*id).or_insert(0) += 1;
        }
        for (id, n) in wanted {
            let group = self.players[seat]
                .hand
                .find(id)
                .ok_or(DecisionError::ObjectNotFound(id.0))?;
            if group.qty < Qty::from(n) {
                return Err(DecisionError::InsufficientQuantity);
            }
        }
        Ok(())
    }

    /// Submits a player decision or sandbox action.
    ///
    /// A rejected decision leaves the game unchanged. An accepted decision is appended to the
    /// decision log and invalidates the pending request, so call `advance` before the next one.
    pub fn submit(&mut self, decision: Decision) -> Result<(), DecisionError> {
        let saved_ids = self.next_group_id;
        let result = self.apply(decision);
        match result {
            Ok(()) => self.pending_request = None,
            // Failed decisions are not logged, so they must not consume ids either.
            Err(_) => self.next_group_id = saved_ids,
        }
        result
    }

    fn apply(&mut self, decision: Decision) -> Result<(), DecisionError> {
        if matches!(self.stage, GameStage::Over(_)) {
            return Err(DecisionError::GameAlreadyOver);
        }

        match decision {
            Decision::Keep => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                match req {
                    DecisionRequest::Mulligan { seat, .. } => {
                        self.players[*seat].declared_keep = true;
                        self.decision_log.push(Decision::Keep);
                        Ok(())
                    }
                    _ => Err(DecisionError::InvalidDecision(
                        "Keep is only valid during mulligan declaration".to_string(),
                    )),
                }
            }
            Decision::Mulligan => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                match req {
                    DecisionRequest::Mulligan { seat, .. } => {
                        let seat = *seat;
                        if self.players[seat].mulligan_count as usize
                            >= self.config.starting_hand_size
                        {
                            return Err(DecisionError::InvalidDecision(
                                "No cards left to mulligan".to_string(),
                            ));
                        }
                        self.players[seat].mulligan_count += 1;

                        // Shuffle hand back into library
                        let hand_groups = std::mem::take(&mut self.players[seat].hand.groups);
                        let library_runs = std::mem::take(&mut self.players[seat].library.runs);
                        let mut counted: Vec<(ObjectState, Qty)> = Vec::new();
                        let all = hand_groups
                            .into_iter()
                            .map(|g| (g.state, g.qty))
                            .chain(library_runs.into_iter().map(|g| (g.state, g.qty)));
                        for (state, qty) in all {
                            if let Some(entry) = counted.iter_mut().find(|(s, _)| *s == state) {
                                entry.1 += &qty;
                            } else {
                                counted.push((state, qty));
                            }
                        }

                        for (state, qty) in self.rng.shuffle_multiset(counted) {
                            let gid = self.gen_group_id();
                            self.players[seat]
                                .library
                                .push_bottom(Group::new(gid, state, qty));
                        }

                        // Draw fresh hand
                        self.draw_cards(seat, self.config.starting_hand_size);

                        self.decision_log.push(Decision::Mulligan);
                        Ok(())
                    }
                    _ => Err(DecisionError::InvalidDecision(
                        "Mulligan is only valid during mulligan declaration".to_string(),
                    )),
                }
            }
            Decision::LondonMulliganBottom { card_ids } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                match req {
                    DecisionRequest::LondonMulliganBottom { seat, count, cards } => {
                        let seat = *seat;
                        let count = *count;
                        let cards = cards.clone();
                        self.validate_hand_picks(seat, &card_ids, &cards, count)?;

                        for &gid in &card_ids {
                            let new_split_id = self.gen_group_id();
                            let split_group = self.players[seat]
                                .hand
                                .split_off(gid, &Qty::ONE, new_split_id)
                                .ok_or(DecisionError::ObjectNotFound(gid.0))?;

                            // Rule 400.7: New identity on zone change
                            self.lki
                                .record(gid, split_group.state.clone(), ZoneId::Hand(seat));
                            let new_gid = self.gen_group_id();
                            self.players[seat].library.push_bottom(Group::new(
                                new_gid,
                                split_group.state,
                                Qty::ONE,
                            ));
                        }

                        self.players[seat].bottom_done = true;
                        self.decision_log
                            .push(Decision::LondonMulliganBottom { card_ids });
                        Ok(())
                    }
                    _ => Err(DecisionError::InvalidDecision(
                        "LondonMulliganBottom is only valid during mulligan bottoming".to_string(),
                    )),
                }
            }
            Decision::PassPriority => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                match req {
                    DecisionRequest::Priority { seat, .. } => {
                        let current_seat = *seat;
                        let alive = self.players.iter().filter(|p| !p.lost).count();
                        self.consecutive_passes += 1;
                        self.decision_log.push(Decision::PassPriority);

                        if self.consecutive_passes >= alive {
                            // All players passed in succession
                            self.consecutive_passes = 0;
                            if let Some(next_step) = self.step.next() {
                                self.step = next_step;
                                self.phase = self.step.phase();
                                if self.step.receives_priority() {
                                    self.priority_player = Some(self.active_player);
                                } else {
                                    self.priority_player = None;
                                }
                            } else {
                                // Cleanup finished -> handled by advance()
                                self.step = Step::Cleanup;
                                self.priority_player = None;
                            }
                        } else {
                            // Priority passes to next seat in APNAP order (rule 101.4)
                            self.priority_player = Some(self.next_alive(current_seat));
                        }

                        Ok(())
                    }
                    _ => Err(DecisionError::InvalidDecision(
                        "PassPriority is only valid when holding priority".to_string(),
                    )),
                }
            }
            Decision::PlayLand { group_id } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                match req {
                    DecisionRequest::Priority {
                        seat,
                        can_play_land,
                        legal_lands,
                    } => {
                        if !can_play_land || !legal_lands.contains(&group_id) {
                            return Err(DecisionError::InvalidDecision(
                                "Cannot play land right now or illegal land choice".to_string(),
                            ));
                        }
                        let seat = *seat;
                        let new_split_id = self.gen_group_id();
                        let split_group = self.players[seat]
                            .hand
                            .split_off(group_id, &Qty::ONE, new_split_id)
                            .ok_or(DecisionError::ObjectNotFound(group_id.0))?;

                        // Rule 400.7: Object changes zones, gets new id, snapshot to LKI
                        self.lki
                            .record(group_id, split_group.state.clone(), ZoneId::Hand(seat));

                        let mut battlefield_state = split_group.state;
                        battlefield_state.summoning_sick = false;

                        let new_gid = self.gen_group_id();
                        self.battlefield
                            .insert(battlefield_state, Qty::ONE, false, new_gid);

                        self.lands_played_this_turn += 1;
                        self.consecutive_passes = 0;
                        self.priority_player = Some(self.active_player);

                        self.decision_log.push(Decision::PlayLand { group_id });
                        Ok(())
                    }
                    _ => Err(DecisionError::InvalidDecision(
                        "PlayLand is only valid when priority permits land play".to_string(),
                    )),
                }
            }
            Decision::Discard { card_ids } => {
                let req = self.pending_request.as_ref().ok_or_else(|| {
                    DecisionError::InvalidDecision("No pending request".to_string())
                })?;
                match req {
                    DecisionRequest::DiscardToHandSize { seat, count, cards } => {
                        let seat = *seat;
                        let count = *count;
                        let cards = cards.clone();
                        self.validate_hand_picks(seat, &card_ids, &cards, count)?;

                        for &gid in &card_ids {
                            let new_split_id = self.gen_group_id();
                            let split_group = self.players[seat]
                                .hand
                                .split_off(gid, &Qty::ONE, new_split_id)
                                .ok_or(DecisionError::ObjectNotFound(gid.0))?;

                            self.lki
                                .record(gid, split_group.state.clone(), ZoneId::Hand(seat));
                            let new_gid = self.gen_group_id();
                            self.players[seat].graveyard.push_top(Group::new(
                                new_gid,
                                split_group.state,
                                Qty::ONE,
                            ));
                        }

                        self.has_discarded_in_cleanup = true;
                        self.decision_log.push(Decision::Discard { card_ids });
                        Ok(())
                    }
                    _ => Err(DecisionError::InvalidDecision(
                        "Discard is only valid when discarding to hand size".to_string(),
                    )),
                }
            }
            Decision::CreateTokens {
                seat,
                definition,
                qty,
            } => {
                if seat >= self.players.len() || self.players[seat].lost {
                    return Err(DecisionError::WrongSeat);
                }
                if !qty.is_positive() {
                    return Err(DecisionError::InsufficientQuantity);
                }
                let state = ObjectState::new_token(definition.clone(), PlayerId(seat));
                let gid = self.gen_group_id();
                self.battlefield.insert(state, qty.clone(), false, gid);
                self.decision_log.push(Decision::CreateTokens {
                    seat,
                    definition,
                    qty,
                });
                Ok(())
            }
            Decision::MoveObjects {
                from_zone,
                to_zone,
                group_id,
                qty,
            } => {
                match to_zone {
                    ZoneId::Hand(s) | ZoneId::Graveyard(s) | ZoneId::Library(s)
                        if s >= self.players.len() =>
                    {
                        return Err(DecisionError::WrongSeat);
                    }
                    _ => {}
                }
                let new_split_id = self.gen_group_id();
                let split = match from_zone {
                    ZoneId::Battlefield => self.battlefield.split_off(group_id, &qty, new_split_id),
                    ZoneId::Exile => self.exile.split_off(group_id, &qty, new_split_id),
                    ZoneId::Command => self.command.split_off(group_id, &qty, new_split_id),
                    ZoneId::Hand(s) => {
                        if s >= self.players.len() {
                            return Err(DecisionError::WrongSeat);
                        }
                        self.players[s].hand.split_off(group_id, &qty, new_split_id)
                    }
                    _ => {
                        return Err(DecisionError::ZoneError(
                            "Arbitrary move from ordered zone not supported in sandbox".to_string(),
                        ));
                    }
                };

                let group = split.ok_or(DecisionError::ObjectNotFound(group_id.0))?;
                self.lki.record(group_id, group.state.clone(), from_zone);

                // Insert into target zone
                let new_gid = self.gen_group_id();
                match to_zone {
                    ZoneId::Battlefield => {
                        self.battlefield
                            .insert(group.state, qty.clone(), false, new_gid);
                    }
                    ZoneId::Exile => {
                        self.exile.insert(group.state, qty.clone(), false, new_gid);
                    }
                    ZoneId::Command => {
                        self.command
                            .insert(group.state, qty.clone(), false, new_gid);
                    }
                    ZoneId::Hand(s) => {
                        if s >= self.players.len() {
                            return Err(DecisionError::WrongSeat);
                        }
                        self.players[s]
                            .hand
                            .insert(group.state, qty.clone(), false, new_gid);
                    }
                    ZoneId::Graveyard(s) => {
                        if s >= self.players.len() {
                            return Err(DecisionError::WrongSeat);
                        }
                        self.players[s].graveyard.push_top(Group::new(
                            new_gid,
                            group.state,
                            qty.clone(),
                        ));
                    }
                    ZoneId::Library(s) => {
                        if s >= self.players.len() {
                            return Err(DecisionError::WrongSeat);
                        }
                        self.players[s].library.push_top(Group::new(
                            new_gid,
                            group.state,
                            qty.clone(),
                        ));
                    }
                    ZoneId::Stack => {
                        self.stack
                            .push_top(Group::new(new_gid, group.state, qty.clone()));
                    }
                }

                self.decision_log.push(Decision::MoveObjects {
                    from_zone,
                    to_zone,
                    group_id,
                    qty,
                });
                Ok(())
            }
            Decision::SetLife { seat, life } => {
                if seat >= self.players.len() || self.players[seat].lost {
                    return Err(DecisionError::WrongSeat);
                }
                self.players[seat].life = life.clone();
                self.decision_log.push(Decision::SetLife { seat, life });
                Ok(())
            }
        }
    }

    /// Generates a sanitized view for a specific seat (obscuring hidden information).
    pub fn seat_view(&self, viewer_seat: usize) -> SeatView {
        let players = self
            .players
            .iter()
            .enumerate()
            .map(|(seat, p)| {
                let is_viewer = seat == viewer_seat;
                PlayerSeatView {
                    seat,
                    life: p.life.clone(),
                    hand_count: p.hand.total_count(),
                    hand: if is_viewer {
                        Some(p.hand.groups.iter().map(GroupView::from_group).collect())
                    } else {
                        None
                    },
                    library_count: p.library.total_count(),
                    graveyard: p.graveyard.runs.iter().map(GroupView::from_group).collect(),
                }
            })
            .collect();

        SeatView {
            viewer_seat,
            turn_number: self.turn_number,
            active_player: self.active_player,
            priority_player: self.priority_player,
            phase: self.phase,
            step: self.step,
            players,
            battlefield: self
                .battlefield
                .groups
                .iter()
                .map(GroupView::from_group)
                .collect(),
            stack: self.stack.runs.iter().map(GroupView::from_group).collect(),
            exile: self
                .exile
                .groups
                .iter()
                .map(GroupView::from_group)
                .collect(),
            command: self
                .command
                .groups
                .iter()
                .map(GroupView::from_group)
                .collect(),
        }
    }

    /// Generates an omniscient full-information view of the game state.
    pub fn full_view(&self) -> FullView {
        let players = self
            .players
            .iter()
            .map(|p| PlayerFullView {
                seat: p.seat,
                life: p.life.clone(),
                hand: p.hand.groups.clone(),
                library: p.library.runs.clone(),
                graveyard: p.graveyard.runs.clone(),
            })
            .collect();

        FullView {
            turn_number: self.turn_number,
            active_player: self.active_player,
            priority_player: self.priority_player,
            phase: self.phase,
            step: self.step,
            players,
            battlefield: self.battlefield.groups.clone(),
            stack: self.stack.runs.clone(),
            exile: self.exile.groups.clone(),
            command: self.command.groups.clone(),
        }
    }

    /// Serializes game history to a `ReplayFile`.
    pub fn to_replay_file(&self) -> ReplayFile {
        ReplayFile {
            format_version: 1,
            engine_version: crate::ENGINE_VERSION.to_string(),
            config: self.config.clone(),
            decks: self.decks.clone(),
            seed: self.seed,
            decisions: self.decision_log.clone(),
        }
    }
}
