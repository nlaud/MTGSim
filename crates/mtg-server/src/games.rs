//! In-memory game sessions with WebSocket views.

use crate::types::{
    ClientMessage, CreateGameRequest, CreateGameResponse, ReplayGameRequest, ServerMessage,
};
use crate::{AppState, error_response};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use mtg_cards::{DeckSection, FormatKey, parse_decklist, validate_deck};
use mtg_core::protocol::PROTOCOL_VERSION;
use mtg_core::rng::Rng;
use mtg_core::{
    CardCatalog, Decision, DecisionRequest, FormatConfig, FullView, Game, SeatDeck, SeatView,
    replay,
};
use mtg_sim::bot::{Bot, BotContext, candidate_decisions};
use mtg_sim::runner::EliminationOrder;
use mtg_sim::stdio_bot::{BUILTIN_BOTS, builtin_bot};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;

/// One running game and the channel that tells connections the state changed.
pub struct GameSession {
    game: Mutex<Game>,
    bots: Mutex<BotSeats>,
    /// The order in which seats left the game, for the placements of `gameOver`.
    eliminations: Mutex<EliminationOrder>,
    updates: broadcast::Sender<()>,
}

/// The seats that the server plays itself.
struct BotSeats {
    bots: Vec<Option<Box<dyn Bot>>>,
    rng: Rng,
}

impl BotSeats {
    fn none() -> Self {
        Self {
            bots: Vec::new(),
            rng: Rng::seed_from_u64(0),
        }
    }

    fn is_bot(&self, seat: usize) -> bool {
        matches!(self.bots.get(seat), Some(Some(_)))
    }

    /// Plays every pending request that belongs to a bot seat, until a person has to decide or the
    /// game is over.
    fn play(&mut self, game: &mut Game, eliminations: &mut EliminationOrder) {
        if self.bots.iter().all(Option::is_none) {
            return;
        }
        // A guard against a game that never reaches a person or its end.
        for _ in 0..200_000 {
            let Some(request) = game.pending_request.clone() else {
                return;
            };
            let Some(seat) = request.seat() else { return };
            // The controller of a player answers for them (rule 724.5).
            let decider = game.deciding_seat(seat);
            let Some(Some(bot)) = self.bots.get_mut(decider) else {
                return;
            };
            let candidates = candidate_decisions(game);
            let view = game.seat_view(seat);
            let choice = {
                let mut ctx =
                    BotContext::new(seat, &view, &request, &mut self.rng, &candidates, game);
                bot.decide(&mut ctx)
            };
            let accepted = !is_sandbox(&choice) && game.submit(choice).is_ok();
            if !accepted {
                // A refused bot decision is replaced by a legal one, as in the batch runner.
                let Some(first) = candidates.into_iter().next() else {
                    return;
                };
                if game.submit(first).is_err() {
                    return;
                }
            }
            game.advance();
            eliminations.observe(game);
        }
    }
}

impl GameSession {
    fn new(game: Game, bots: BotSeats, eliminations: EliminationOrder) -> Self {
        let (updates, _) = broadcast::channel(64);
        Self {
            game: Mutex::new(game),
            bots: Mutex::new(bots),
            eliminations: Mutex::new(eliminations),
            updates,
        }
    }

    fn lock_bots(&self) -> std::sync::MutexGuard<'_, BotSeats> {
        self.bots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_eliminations(&self) -> std::sync::MutexGuard<'_, EliminationOrder> {
        self.eliminations
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Game> {
        self.game.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// All games, by id. Games live in memory only.
#[derive(Clone, Default)]
pub struct GameRegistry {
    games: Arc<Mutex<HashMap<String, Arc<GameSession>>>>,
    counter: Arc<AtomicU64>,
}

impl GameRegistry {
    fn insert(&self, game: Game, bots: BotSeats, eliminations: EliminationOrder) -> String {
        let n = self.counter.fetch_add(1, Ordering::Relaxed);
        let nanos = now_nanos();
        let id = format!("{:x}{:03x}", nanos & 0xffff_ffff_ffff, n & 0xfff);
        self.games
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                id.clone(),
                Arc::new(GameSession::new(game, bots, eliminations)),
            );
        id
    }

    fn get(&self, id: &str) -> Option<Arc<GameSession>> {
        self.games
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .cloned()
    }

    fn next_seed(&self) -> u64 {
        let n = self.counter.fetch_add(1, Ordering::Relaxed);
        let mut sm = mtg_core::rng::SplitMix64::new(now_nanos() as u64 ^ n.rotate_left(32));
        // Below 2^53 so JavaScript reads the seed exactly.
        sm.next_u64() & ((1u64 << 53) - 1)
    }
}

fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// A deck of a game: what one seat brings, and the format the deck was saved for.
struct ResolvedDeck {
    /// The name the deck has in the deck manager, for messages.
    name: String,
    format: FormatKey,
    seat: SeatDeck,
}

/// Resolves a deck slug to the oracle ids of its main deck, one entry per card, with its
/// commanders and companion.
fn resolve_deck(state: &AppState, slug: &str) -> Result<ResolvedDeck, String> {
    let detail = state
        .deck_store
        .get(slug)?
        .ok_or_else(|| format!("Deck '{slug}' not found"))?;
    let parsed = parse_decklist(&detail.text);
    let report = validate_deck(&parsed, detail.format, Some(&state.db));
    let mut seat = SeatDeck::default();
    for entry in &report.entries {
        let oracle_id = entry.oracle_id.clone().ok_or_else(|| {
            format!(
                "Card '{}' in deck '{}' is not recognized",
                entry.typed_name, detail.name
            )
        })?;
        if let Some(letters) = &entry.circled
            && !seat.circled.iter().any(|(id, _)| *id == oracle_id)
        {
            seat.circled.push((oracle_id.clone(), letters.clone()));
        }
        match entry.section {
            DeckSection::Deck => {
                seat.main
                    .extend(std::iter::repeat_n(oracle_id, entry.quantity as usize));
            }
            DeckSection::Commander => {
                seat.commanders
                    .extend(std::iter::repeat_n(oracle_id, entry.quantity as usize));
            }
            DeckSection::Companion => seat.companion = Some(oracle_id),
            DeckSection::Sideboard => {
                seat.sideboard
                    .extend(std::iter::repeat_n(oracle_id, entry.quantity as usize));
            }
        }
    }
    if seat.main.is_empty() {
        return Err(format!("Deck '{}' has no cards", detail.name));
    }
    seat.stickers = mtg_core::stickers::default_sticker_sheet();
    Ok(ResolvedDeck {
        name: detail.name,
        format: detail.format,
        seat,
    })
}

/// The rules of a new game: the format, and a note when the choice was not obvious.
struct GameRules {
    format: FormatKey,
    config: FormatConfig,
    note: Option<String>,
}

/// Works out the rules of a game from the request and its decks.
fn game_rules(
    requested: Option<FormatKey>,
    given: Option<FormatConfig>,
    decks: &[ResolvedDeck],
) -> Result<GameRules, String> {
    let seats = decks.len();
    if let Some(format) = requested.filter(|f| *f != FormatKey::Freeform) {
        let wrong: Vec<String> = decks
            .iter()
            .filter(|d| d.format != format)
            .map(|d| format!("'{}' ({})", d.name, d.format.display_name()))
            .collect();
        if !wrong.is_empty() {
            return Err(format!(
                "The game is {}, but these decks are for another format: {}",
                format.display_name(),
                wrong.join(", ")
            ));
        }
    }
    let shared = decks
        .first()
        .map(|d| d.format)
        .filter(|f| decks.iter().all(|d| d.format == *f));
    let (format, note) = match (requested, shared) {
        (Some(format), _) | (None, Some(format)) => (format, None),
        (None, None) => (
            FormatKey::Freeform,
            Some(
                "The decks are for different formats, so the game uses Freeform rules".to_string(),
            ),
        ),
    };
    let preset = format.format(seats);
    if !preset.players.contains(&seats) {
        return Err(format!(
            "{} needs {} to {} seats, got {seats}",
            format.display_name(),
            preset.players.start(),
            preset.players.end()
        ));
    }
    if preset.game.commander.is_some()
        && let Some(deck) = decks.iter().find(|d| d.seat.commanders.is_empty())
    {
        return Err(format!(
            "Deck '{}' has no commander, which {} needs",
            deck.name,
            format.display_name()
        ));
    }
    let config = match given {
        Some(config) if config.player_count != seats => {
            return Err("Format player count must match the number of decks".to_string());
        }
        Some(config) => config,
        None => preset.game,
    };
    Ok(GameRules {
        format,
        config,
        note,
    })
}

pub async fn handle_game_create(
    State(state): State<AppState>,
    Json(req): Json<CreateGameRequest>,
) -> Response {
    let seats = req.deck_slugs.len();
    if seats < 2 {
        return error_response(StatusCode::BAD_REQUEST, "A game needs at least two seats");
    }
    let seed = req.seed.unwrap_or_else(|| state.games.next_seed());
    let bot_names = match req.bots {
        Some(names) if names.len() != seats => {
            return error_response(StatusCode::BAD_REQUEST, "Bots must have one entry per seat");
        }
        Some(names) => names,
        None => vec![None; seats],
    };
    let mut bots = Vec::new();
    for name in &bot_names {
        match name {
            None => bots.push(None),
            Some(name) => match builtin_bot(name) {
                Some(bot) => bots.push(Some(bot)),
                None => {
                    return error_response(
                        StatusCode::BAD_REQUEST,
                        &format!(
                            "Unknown bot '{name}', expected one of: {}",
                            BUILTIN_BOTS.join(", ")
                        ),
                    );
                }
            },
        }
    }
    let mut bot_seats = BotSeats {
        bots,
        rng: Rng::seed_from_u64(seed ^ 0x6a09_e667_f3bc_c908),
    };

    let worker_state = state.clone();
    let slugs = req.deck_slugs;
    let (requested, given) = (req.format, req.config);
    let built = tokio::task::spawn_blocking(
        move || -> Result<(Game, BotSeats, EliminationOrder, GameRules), String> {
            let mut decks = Vec::new();
            for slug in &slugs {
                decks.push(resolve_deck(&worker_state, slug)?);
            }
            let rules = game_rules(requested, given, &decks)?;
            let seat_decks: Vec<SeatDeck> = decks.into_iter().map(|d| d.seat).collect();
            let ids: BTreeSet<String> = seat_decks
                .iter()
                .flat_map(|d| {
                    d.main
                        .iter()
                        .chain(&d.commanders)
                        .chain(&d.companion)
                        .chain(&d.sideboard)
                })
                .cloned()
                .collect();
            let catalog: Arc<dyn CardCatalog> = Arc::new(worker_state.db.game_catalog(&ids)?);
            let mut game = Game::new(rules.config.clone(), seat_decks, seed, catalog)
                .map_err(|e| e.to_string())?;
            let mut eliminations = EliminationOrder::new(game.players.len());
            game.advance();
            eliminations.observe(&game);
            bot_seats.play(&mut game, &mut eliminations);
            Ok((game, bot_seats, eliminations, rules))
        },
    )
    .await;

    match built {
        Ok(Ok((game, bot_seats, eliminations, rules))) => {
            let game_id = state.games.insert(game, bot_seats, eliminations);
            (
                StatusCode::CREATED,
                Json(CreateGameResponse {
                    game_id,
                    format: rules.format,
                    note: rules.note,
                }),
            )
                .into_response()
        }
        Ok(Err(message)) => error_response(StatusCode::BAD_REQUEST, &message),
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "Game creation failed"),
    }
}

pub async fn handle_game_replay_start(
    State(state): State<AppState>,
    Json(req): Json<ReplayGameRequest>,
) -> Response {
    let worker_state = state.clone();
    let built = tokio::task::spawn_blocking(move || -> Result<Game, String> {
        let ids: BTreeSet<String> = req
            .replay
            .seat_decks()
            .iter()
            .flat_map(|d| {
                d.main
                    .iter()
                    .chain(&d.commanders)
                    .chain(&d.companion)
                    .chain(&d.sideboard)
            })
            .cloned()
            .collect();
        let catalog: Arc<dyn CardCatalog> = Arc::new(worker_state.db.game_catalog(&ids)?);
        replay(&req.replay, catalog, req.upto).map_err(|e| e.to_string())
    })
    .await;

    match built {
        Ok(Ok(game)) => {
            // A replay is rebuilt from its decisions, so the order in which seats left is not
            // known: the seats that have lost by now leave together.
            let mut eliminations = EliminationOrder::new(game.players.len());
            eliminations.observe(&game);
            let format = if game.config.commander.is_some() {
                FormatKey::Commander
            } else {
                FormatKey::Freeform
            };
            let game_id = state.games.insert(game, BotSeats::none(), eliminations);
            (
                StatusCode::CREATED,
                Json(CreateGameResponse {
                    game_id,
                    format,
                    note: None,
                }),
            )
                .into_response()
        }
        Ok(Err(message)) => error_response(StatusCode::BAD_REQUEST, &message),
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "Replay failed"),
    }
}

pub async fn handle_game_replay_file(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match state.games.get(&id) {
        Some(session) => Json(session.lock().to_replay_file()).into_response(),
        None => error_response(StatusCode::NOT_FOUND, "Game not found"),
    }
}

#[derive(Debug, Deserialize)]
pub struct WsQuery {
    view: Option<String>,
}

/// Who a socket is watching as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Viewer {
    Seat(usize),
    Full,
}

pub async fn handle_game_ws(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Query(query): Query<WsQuery>,
    upgrade: WebSocketUpgrade,
) -> Response {
    let Some(session) = state.games.get(&id) else {
        return error_response(StatusCode::NOT_FOUND, "Game not found");
    };
    let seats = session.lock().players.len();
    let viewer = match query.view.as_deref() {
        Some("full") => Viewer::Full,
        Some(text) => match text.parse::<usize>() {
            Ok(seat) if seat < seats => Viewer::Seat(seat),
            _ => return error_response(StatusCode::BAD_REQUEST, "Unknown seat in view"),
        },
        None => return error_response(StatusCode::BAD_REQUEST, "Missing view parameter"),
    };
    upgrade.on_upgrade(move |socket| run_socket(socket, session, viewer))
}

/// The pending request, but only for the seat that has to answer it (or everyone on game over).
fn request_for(
    viewer: Viewer,
    request: Option<&DecisionRequest>,
    decider: Option<usize>,
) -> Option<DecisionRequest> {
    let request = request?;
    match (viewer, request) {
        (Viewer::Full, _) | (_, DecisionRequest::GameOver(_)) => Some(request.clone()),
        (Viewer::Seat(seat), _) if decider == Some(seat) => Some(request.clone()),
        _ => None,
    }
}

/// The view of a seat for a person: with the text of the abilities they can activate.
pub(crate) fn shown_seat_view(game: &Game, seat: usize) -> SeatView {
    let mut view = game.seat_view(seat);
    view.ability_texts = Some(game.ability_texts());
    view
}

/// The full view for a person: with the text of the abilities in play.
pub(crate) fn shown_full_view(game: &Game) -> FullView {
    let mut view = game.full_view();
    view.ability_texts = Some(game.ability_texts());
    view
}

fn message_for(game: &Game, viewer: Viewer) -> ServerMessage {
    let decision_request = request_for(
        viewer,
        game.pending_request.as_ref(),
        game.request_decider(),
    );
    match viewer {
        Viewer::Full => ServerMessage::FullView {
            view: shown_full_view(game),
            decision_request,
        },
        Viewer::Seat(seat) => ServerMessage::SeatView {
            view: shown_seat_view(game, seat),
            decision_request,
        },
    }
}

/// The view, followed by `gameOver` when the game has ended.
fn messages_for(
    game: &Game,
    eliminations: &EliminationOrder,
    viewer: Viewer,
) -> Vec<ServerMessage> {
    let mut messages = vec![message_for(game, viewer)];
    if let Some(DecisionRequest::GameOver(over)) = &game.pending_request {
        // The seats still in the game share first place, and the others follow in the reverse
        // order in which they left, as in a simulator run.
        let mut eliminations = eliminations.clone();
        eliminations.observe(game);
        let placements = eliminations.placements();
        messages.push(ServerMessage::GameOver {
            placements,
            reason: over.reason.clone(),
        });
    }
    messages
}

fn hello_for(game: &Game, viewer: Viewer) -> ServerMessage {
    ServerMessage::Hello {
        protocol_version: PROTOCOL_VERSION,
        seat: match viewer {
            Viewer::Seat(seat) => Some(seat),
            Viewer::Full => None,
        },
        player_count: game.players.len(),
    }
}

fn is_sandbox(decision: &Decision) -> bool {
    matches!(
        decision,
        Decision::CreateTokens { .. } | Decision::MoveObjects { .. } | Decision::SetLife { .. }
    )
}

/// Applies a client decision. Seat sockets may only answer their own pending request.
fn apply_client_message(session: &GameSession, viewer: Viewer, text: &str) -> Result<(), String> {
    let ClientMessage::Decision { decision, answers } =
        serde_json::from_str(text).map_err(|e| format!("Bad message: {e}"))?;
    let mut game = session.lock();
    // A decision made on an older view answers a request that is gone when a decision that
    // answered a request came after that view, such as a second press of a key before the new
    // view came. The views that come next show the client where the game is, so it is dropped
    // without an error. Sandbox commands in between leave the request as it was.
    let concede = matches!(decision, Decision::Concede { .. });
    let stale = answers.is_some_and(|index| {
        game.decision_log
            .get(index..)
            .is_none_or(|later| later.iter().any(Decision::answers_request))
    });
    if !concede && stale {
        return Ok(());
    }
    if let Viewer::Seat(seat) = viewer {
        if is_sandbox(&decision) {
            return Err("Sandbox commands need the full view".to_string());
        }
        if session.lock_bots().is_bot(seat) {
            return Err("This seat is played by a bot".to_string());
        }
        // A seat may give up the game at any time, whoever has to decide (rule 104.3a).
        let own_concede = matches!(decision, Decision::Concede { seat: s } if s == seat);
        if matches!(decision, Decision::Concede { .. }) && !own_concede {
            return Err("A seat can only concede for itself".to_string());
        }
        let pending = game.request_decider();
        if !own_concede && pending != Some(seat) {
            return Err("It is not your turn to decide".to_string());
        }
    }
    game.submit(decision).map_err(|e| e.to_string())?;
    game.advance();
    {
        let mut eliminations = session.lock_eliminations();
        eliminations.observe(&game);
        session.lock_bots().play(&mut game, &mut eliminations);
    }
    drop(game);
    // No receivers just means nobody is connected.
    let _ = session.updates.send(());
    Ok(())
}

async fn send_message(socket: &mut WebSocket, message: &ServerMessage) -> bool {
    match serde_json::to_string(message) {
        Ok(text) => socket.send(Message::Text(text.into())).await.is_ok(),
        Err(_) => false,
    }
}

async fn run_socket(mut socket: WebSocket, session: Arc<GameSession>, viewer: Viewer) {
    let mut updates = session.updates.subscribe();
    let first = {
        let game = session.lock();
        let mut messages = vec![hello_for(&game, viewer)];
        messages.extend(messages_for(&game, &session.lock_eliminations(), viewer));
        messages
    };
    for message in &first {
        if !send_message(&mut socket, message).await {
            return;
        }
    }
    loop {
        tokio::select! {
            incoming = socket.recv() => match incoming {
                Some(Ok(Message::Text(text))) => {
                    if let Err(message) = apply_client_message(&session, viewer, text.as_str())
                        && !send_message(&mut socket, &ServerMessage::Error { message }).await
                    {
                        return;
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => return,
                Some(Ok(_)) => {}
            },
            changed = updates.recv() => match changed {
                Ok(()) | Err(broadcast::error::RecvError::Lagged(_)) => {
                    let messages = {
                        let game = session.lock();
                        messages_for(&game, &session.lock_eliminations(), viewer)
                    };
                    for message in &messages {
                        if !send_message(&mut socket, message).await {
                            return;
                        }
                    }
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
        }
    }
}
