use crate::catalog::CardCatalog;
use crate::decision::{Decision, DecisionError, DecisionRequest, GameOver, PriorityAction};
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

/// Events recorded in the game event log.
#[derive(Clone, Debug)]
pub enum LogEvent {
    TurnStart {
        turn_number: u32,
        active_player: usize,
    },
    Draw {
        seat: usize,
        count: usize,
        card_ids: Vec<String>,
    },
    PlayLand {
        seat: usize,
        card_id: String,
    },
    Mulligan {
        seat: usize,
        count: u32,
    },
    Keep {
        seat: usize,
    },
    BottomCards {
        seat: usize,
        count: usize,
        card_ids: Vec<String>,
    },
    Discard {
        seat: usize,
        card_ids: Vec<String>,
    },
    CreateTokens {
        seat: usize,
        name: String,
        qty: Qty,
    },
    MoveObjects {
        from_zone: ZoneId,
        to_zone: ZoneId,
        card_name: String,
        qty: Qty,
    },
    SetLife {
        seat: usize,
        life: Qty,
    },
    PlayerLoss {
        seat: usize,
        reason: String,
    },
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
    /// Chose to mulligan in the current round and draws a new hand when the round ends.
    pub mulligan_pending: bool,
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
            mulligan_pending: false,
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
    pub log_events: Vec<LogEvent>,
}

fn zone_name(zone: &ZoneId) -> String {
    match zone {
        ZoneId::Library(seat) => format!("Seat {}'s library", seat + 1),
        ZoneId::Hand(seat) => format!("Seat {}'s hand", seat + 1),
        ZoneId::Graveyard(seat) => format!("Seat {}'s graveyard", seat + 1),
        ZoneId::Battlefield => "the battlefield".to_string(),
        ZoneId::Stack => "the stack".to_string(),
        ZoneId::Exile => "exile".to_string(),
        ZoneId::Command => "the command zone".to_string(),
    }
}

fn is_zone_visible_to(zone: &ZoneId, viewer: Option<usize>) -> bool {
    let Some(viewer_seat) = viewer else {
        return true;
    };
    match zone {
        ZoneId::Library(_) => false,
        ZoneId::Hand(seat) => *seat == viewer_seat,
        ZoneId::Graveyard(_)
        | ZoneId::Battlefield
        | ZoneId::Stack
        | ZoneId::Exile
        | ZoneId::Command => true,
    }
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
            log_events: Vec::new(),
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

        let mut card_ids = Vec::new();
        for group in drawn {
            let card_id = match &group.state.kind {
                ObjectKind::Card(cid) => cid.clone(),
                ObjectKind::Token(tok) => tok.name.clone(),
            };
            let qty_n = group.qty.to_usize().unwrap_or(1);
            for _ in 0..qty_n {
                card_ids.push(card_id.clone());
            }
            let gid = self.gen_group_id();
            self.players[seat]
                .hand
                .insert(group.state, group.qty, false, gid);
        }

        let total = card_ids.len();
        if total > 0 {
            self.log_events.push(LogEvent::Draw {
                seat,
                count: total,
                card_ids,
            });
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
        for &seat in &newly_lost {
            let reason = if self.players[seat].drew_from_empty {
                "Drew from empty library".to_string()
            } else {
                "Life total reached 0 or less".to_string()
            };
            self.log_events.push(LogEvent::PlayerLoss { seat, reason });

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
            // Rule 103.5: mulligans go in rounds. In turn order from the starting player,
            // each player who has not kept decides. When everyone has decided, every
            // player who chose to mulligan draws a new hand at the same time, and those
            // players decide again in the next round.
            loop {
                for i in 0..player_count {
                    let seat = (self.starting_player + i) % player_count;
                    let player = &self.players[seat];
                    if !player.lost && !player.declared_keep && !player.mulligan_pending {
                        let req = DecisionRequest::Mulligan {
                            seat,
                            mulligan_count: player.mulligan_count,
                        };
                        self.pending_request = Some(req.clone());
                        return req;
                    }
                }

                let redraw: Vec<usize> = (0..player_count)
                    .map(|i| (self.starting_player + i) % player_count)
                    .filter(|&seat| self.players[seat].mulligan_pending)
                    .collect();
                if redraw.is_empty() {
                    break;
                }
                for seat in redraw {
                    self.redraw_opening_hand(seat);
                    self.players[seat].mulligan_pending = false;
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
            self.log_events.push(LogEvent::TurnStart {
                turn_number: 1,
                active_player: self.starting_player,
            });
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
                    let req = self.priority_request(seat);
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
                    let req = self.priority_request(seat);
                    self.pending_request = Some(req.clone());
                    return req;
                }
                Step::PreCombatMain | Step::PostCombatMain => {
                    let seat = self.priority_player.unwrap_or(self.active_player);
                    let req = self.priority_request(seat);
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
                    let req = self.priority_request(seat);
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
                    self.log_events.push(LogEvent::TurnStart {
                        turn_number: self.turn_number,
                        active_player: self.active_player,
                    });
                    continue;
                }
            }
        }
    }

    /// The next seat after `seat` in turn order that has not lost.
    /// Builds the priority request for `seat`, with every action it can legally take now.
    fn priority_request(&self, seat: usize) -> DecisionRequest {
        DecisionRequest::Priority {
            seat,
            actions: self.legal_priority_actions(seat),
        }
    }

    /// Every action other than passing that `seat` can legally take while it holds
    /// priority. An empty list means the seat can only pass.
    ///
    /// This is the one place that decides what a player can do. When spells and
    /// abilities arrive, each one is listed here only if its timing allows it, its
    /// costs can be paid and each target has at least one legal choice.
    pub fn legal_priority_actions(&self, seat: usize) -> Vec<PriorityAction> {
        let mut actions = Vec::new();

        // Rules 305.1 and 305.2: the active player may play one land during a main
        // phase of their own turn while the stack is empty.
        let main_phase = matches!(self.step, Step::PreCombatMain | Step::PostCombatMain);
        let can_play_land = main_phase
            && seat == self.active_player
            && self.stack.runs.is_empty()
            && self.lands_played_this_turn < 1;
        if can_play_land {
            for group in &self.players[seat].hand.groups {
                if let ObjectKind::Card(ref card_id) = group.state.kind
                    && self.catalog.get(card_id).is_some_and(|d| d.is_land())
                {
                    actions.push(PriorityAction::PlayLand { group_id: group.id });
                }
            }
        }

        actions
    }

    /// Rule 103.5: shuffles the hand of `seat` into its library and draws a new opening hand.
    fn redraw_opening_hand(&mut self, seat: usize) {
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
    }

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
        let saved_log_len = self.log_events.len();
        let result = self.apply(decision);
        match result {
            Ok(()) => self.pending_request = None,
            // Failed decisions are not logged, so they must not consume ids either.
            Err(_) => {
                self.next_group_id = saved_ids;
                self.log_events.truncate(saved_log_len);
            }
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
                        let seat = *seat;
                        self.players[seat].declared_keep = true;
                        self.decision_log.push(Decision::Keep);
                        self.log_events.push(LogEvent::Keep { seat });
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
                        // The new hand comes when every player has decided this round.
                        self.players[seat].mulligan_pending = true;

                        self.decision_log.push(Decision::Mulligan);
                        self.log_events.push(LogEvent::Mulligan {
                            seat,
                            count: self.players[seat].mulligan_count,
                        });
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

                        let mut card_identifiers = Vec::new();
                        for &gid in &card_ids {
                            let g = self.players[seat]
                                .hand
                                .find(gid)
                                .ok_or(DecisionError::ObjectNotFound(gid.0))?;
                            let cid = match &g.state.kind {
                                ObjectKind::Card(id) => id.clone(),
                                ObjectKind::Token(t) => t.name.clone(),
                            };
                            card_identifiers.push(cid);
                        }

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
                        self.log_events.push(LogEvent::BottomCards {
                            seat,
                            count,
                            card_ids: card_identifiers,
                        });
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
                    DecisionRequest::Priority { seat, actions } => {
                        if !actions.contains(&PriorityAction::PlayLand { group_id }) {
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

                        let card_id = match &split_group.state.kind {
                            ObjectKind::Card(id) => id.clone(),
                            ObjectKind::Token(t) => t.name.clone(),
                        };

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
                        self.log_events.push(LogEvent::PlayLand { seat, card_id });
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

                        let mut card_identifiers = Vec::new();
                        for &gid in &card_ids {
                            let g = self.players[seat]
                                .hand
                                .find(gid)
                                .ok_or(DecisionError::ObjectNotFound(gid.0))?;
                            let cid = match &g.state.kind {
                                ObjectKind::Card(id) => id.clone(),
                                ObjectKind::Token(t) => t.name.clone(),
                            };
                            card_identifiers.push(cid);
                        }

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
                        self.log_events.push(LogEvent::Discard {
                            seat,
                            card_ids: card_identifiers,
                        });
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
                    definition: definition.clone(),
                    qty: qty.clone(),
                });
                self.log_events.push(LogEvent::CreateTokens {
                    seat,
                    name: definition.name,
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

                let card_name = match &group.state.kind {
                    ObjectKind::Card(id) => self.card_name(id),
                    ObjectKind::Token(t) => t.name.clone(),
                };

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
                    qty: qty.clone(),
                });
                self.log_events.push(LogEvent::MoveObjects {
                    from_zone,
                    to_zone,
                    card_name,
                    qty,
                });
                Ok(())
            }
            Decision::SetLife { seat, life } => {
                if seat >= self.players.len() || self.players[seat].lost {
                    return Err(DecisionError::WrongSeat);
                }
                self.players[seat].life = life.clone();
                self.decision_log.push(Decision::SetLife {
                    seat,
                    life: life.clone(),
                });
                self.log_events.push(LogEvent::SetLife { seat, life });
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
            log: self.seat_log(viewer_seat),
            decision_index: self.decision_log.len(),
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
            log: self.full_log(),
            decision_index: self.decision_log.len(),
        }
    }

    pub fn card_name(&self, card_id: &str) -> String {
        self.catalog
            .get(card_id)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| card_id.to_string())
    }

    pub fn format_event(&self, event: &LogEvent, viewer: Option<usize>) -> String {
        match event {
            LogEvent::TurnStart {
                turn_number,
                active_player,
            } => {
                format!("Turn {turn_number} - Seat {}", active_player + 1)
            }
            LogEvent::Draw {
                seat,
                count,
                card_ids: _,
            } => {
                let s = seat + 1;
                if *count == 1 {
                    format!("Seat {s} draws a card")
                } else {
                    format!("Seat {s} draws {count} cards")
                }
            }
            LogEvent::PlayLand { seat, card_id } => {
                format!("Seat {} plays {}", seat + 1, self.card_name(card_id))
            }
            LogEvent::Mulligan { seat, count } => {
                if *count <= 1 {
                    format!("Seat {} mulligans", seat + 1)
                } else {
                    format!("Seat {} mulligans again ({count} in all)", seat + 1)
                }
            }
            LogEvent::Keep { seat } => {
                format!("Seat {} keeps", seat + 1)
            }
            LogEvent::BottomCards {
                seat,
                count,
                card_ids,
            } => {
                let s = seat + 1;
                if viewer.is_none() || viewer == Some(*seat) {
                    let names: Vec<_> = card_ids.iter().map(|id| self.card_name(id)).collect();
                    format!("Seat {s} puts {} on the bottom", names.join(", "))
                } else {
                    format!(
                        "Seat {s} puts {count} card{} on the bottom",
                        if *count == 1 { "" } else { "s" }
                    )
                }
            }
            LogEvent::Discard { seat, card_ids } => {
                let names: Vec<_> = card_ids.iter().map(|id| self.card_name(id)).collect();
                format!("Seat {} discards {}", seat + 1, names.join(", "))
            }
            LogEvent::CreateTokens { seat, name, qty } => {
                format!(
                    "Seat {} creates {qty} {name} token{}",
                    seat + 1,
                    if *qty == Qty::ONE { "" } else { "s" }
                )
            }
            LogEvent::MoveObjects {
                from_zone,
                to_zone,
                card_name,
                qty,
            } => {
                let from_str = zone_name(from_zone);
                let to_str = zone_name(to_zone);
                let both_visible =
                    is_zone_visible_to(from_zone, viewer) && is_zone_visible_to(to_zone, viewer);
                if both_visible {
                    format!("Moved {qty} {card_name} from {from_str} to {to_str}")
                } else {
                    let card_desc = if qty == &Qty::ONE {
                        "1 card".to_string()
                    } else {
                        format!("{qty} cards")
                    };
                    format!("Moved {card_desc} from {from_str} to {to_str}")
                }
            }
            LogEvent::SetLife { seat, life } => {
                format!("Seat {} life set to {life}", seat + 1)
            }
            LogEvent::PlayerLoss { seat, reason } => {
                format!("Seat {} lost: {reason}", seat + 1)
            }
        }
    }

    pub fn seat_log(&self, viewer_seat: usize) -> Vec<String> {
        self.log_events
            .iter()
            .map(|e| self.format_event(e, Some(viewer_seat)))
            .collect()
    }

    pub fn full_log(&self) -> Vec<String> {
        self.log_events
            .iter()
            .map(|e| self.format_event(e, None))
            .collect()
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
