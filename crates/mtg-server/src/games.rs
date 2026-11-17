//! In-memory game sessions with WebSocket views.

use crate::types::{
    ClientMessage, CreateGameRequest, CreateGameResponse, ReplayGameRequest, ServerMessage,
};
use crate::{AppState, error_response};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use mtg_cards::{CardDatabase, DeckSection, parse_decklist, validate_deck};
use mtg_core::{
    CardCatalog, CardDef, CardType, Decision, DecisionRequest, Game, SimpleCatalog, replay,
};
use serde::Deserialize;
use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::broadcast;

/// One running game and the channel that tells connections the state changed.
pub struct GameSession {
    game: Mutex<Game>,
    updates: broadcast::Sender<()>,
}

impl GameSession {
    fn new(game: Game) -> Self {
        let (updates, _) = broadcast::channel(64);
        Self {
            game: Mutex::new(game),
            updates,
        }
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
    fn insert(&self, game: Game) -> String {
        let n = self.counter.fetch_add(1, Ordering::Relaxed);
        let nanos = now_nanos();
        let id = format!("{:x}{:03x}", nanos & 0xffff_ffff_ffff, n & 0xfff);
        self.games
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.clone(), Arc::new(GameSession::new(game)));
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

/// Parses the card types out of a type line, ignoring the subtype part after the dash.
fn card_types_from_type_line(type_line: &str) -> Vec<CardType> {
    let mut types = Vec::new();
    // Only the front face's types before its subtypes count.
    for word in type_line.split_whitespace() {
        let ty = match word {
            "\u{2014}" | "-" | "//" => break,
            "Land" => CardType::Land,
            "Creature" => CardType::Creature,
            "Artifact" => CardType::Artifact,
            "Enchantment" => CardType::Enchantment,
            "Planeswalker" => CardType::Planeswalker,
            "Instant" => CardType::Instant,
            "Sorcery" => CardType::Sorcery,
            "Battle" => CardType::Battle,
            _ => continue,
        };
        if !types.contains(&ty) {
            types.push(ty);
        }
    }
    types
}

/// Builds a catalog of the given card ids (oracle ids) from the card database.
fn build_catalog(db: &CardDatabase, card_ids: &BTreeSet<String>) -> Result<SimpleCatalog, String> {
    let mut catalog = SimpleCatalog::new();
    for id in card_ids {
        let detail = db
            .get_card(id)
            .map_err(|e| format!("Card lookup failed: {e}"))?
            .ok_or_else(|| format!("Unknown card id {id}"))?;
        catalog.add(CardDef::new(
            id.clone(),
            detail.name,
            card_types_from_type_line(&detail.type_line),
        ));
    }
    Ok(catalog)
}

/// Resolves a deck slug to the oracle ids of its main deck, one entry per card.
fn resolve_deck(state: &AppState, slug: &str) -> Result<Vec<String>, String> {
    let detail = state
        .deck_store
        .get(slug)?
        .ok_or_else(|| format!("Deck '{slug}' not found"))?;
    let parsed = parse_decklist(&detail.text);
    let report = validate_deck(&parsed, detail.format, Some(&state.db));
    let mut cards = Vec::new();
    for entry in &report.entries {
        if entry.section != DeckSection::Deck {
            continue;
        }
        let oracle_id = entry.oracle_id.clone().ok_or_else(|| {
            format!(
                "Card '{}' in deck '{slug}' is not recognized",
                entry.typed_name
            )
        })?;
        for _ in 0..entry.quantity {
            cards.push(oracle_id.clone());
        }
    }
    if cards.is_empty() {
        return Err(format!("Deck '{slug}' has no cards"));
    }
    Ok(cards)
}

pub async fn handle_game_create(
    State(state): State<AppState>,
    Json(req): Json<CreateGameRequest>,
) -> Response {
    let seats = req.deck_slugs.len();
    if seats < 2 {
        return error_response(StatusCode::BAD_REQUEST, "A game needs at least two seats");
    }
    let given = req.config.is_some();
    let mut config = req.config.unwrap_or_default();
    if !given {
        config.player_count = seats;
    } else if config.player_count != seats {
        return error_response(
            StatusCode::BAD_REQUEST,
            "Format player count must match the number of decks",
        );
    }
    let seed = req.seed.unwrap_or_else(|| state.games.next_seed());

    let worker_state = state.clone();
    let slugs = req.deck_slugs;
    let built = tokio::task::spawn_blocking(move || -> Result<Game, String> {
        let mut decks = Vec::new();
        for slug in &slugs {
            decks.push(resolve_deck(&worker_state, slug)?);
        }
        let ids: BTreeSet<String> = decks.iter().flatten().cloned().collect();
        let catalog: Arc<dyn CardCatalog> = Arc::new(build_catalog(&worker_state.db, &ids)?);
        let mut game = Game::new(config, decks, seed, catalog).map_err(|e| e.to_string())?;
        game.advance();
        Ok(game)
    })
    .await;

    match built {
        Ok(Ok(game)) => {
            let game_id = state.games.insert(game);
            (StatusCode::CREATED, Json(CreateGameResponse { game_id })).into_response()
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
        let ids: BTreeSet<String> = req.replay.decks.iter().flatten().cloned().collect();
        let catalog: Arc<dyn CardCatalog> = Arc::new(build_catalog(&worker_state.db, &ids)?);
        replay(&req.replay, catalog, req.upto).map_err(|e| e.to_string())
    })
    .await;

    match built {
        Ok(Ok(game)) => {
            let game_id = state.games.insert(game);
            (StatusCode::CREATED, Json(CreateGameResponse { game_id })).into_response()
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
fn request_for(viewer: Viewer, request: Option<&DecisionRequest>) -> Option<DecisionRequest> {
    let request = request?;
    match (viewer, request) {
        (Viewer::Full, _) | (_, DecisionRequest::GameOver(_)) => Some(request.clone()),
        (Viewer::Seat(seat), req) if req.seat() == Some(seat) => Some(request.clone()),
        _ => None,
    }
}

fn message_for(game: &Game, viewer: Viewer) -> ServerMessage {
    let decision_request = request_for(viewer, game.pending_request.as_ref());
    match viewer {
        Viewer::Full => ServerMessage::FullView {
            view: game.full_view(),
            decision_request,
        },
        Viewer::Seat(seat) => ServerMessage::SeatView {
            view: game.seat_view(seat),
            decision_request,
        },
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
    let ClientMessage::Decision { decision } =
        serde_json::from_str(text).map_err(|e| format!("Bad message: {e}"))?;
    let mut game = session.lock();
    if let Viewer::Seat(seat) = viewer {
        if is_sandbox(&decision) {
            return Err("Sandbox commands need the full view".to_string());
        }
        let pending = game.pending_request.as_ref().and_then(|r| r.seat());
        if pending != Some(seat) {
            return Err("It is not your turn to decide".to_string());
        }
    }
    game.submit(decision).map_err(|e| e.to_string())?;
    game.advance();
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
    let first = message_for(&session.lock(), viewer);
    if !send_message(&mut socket, &first).await {
        return;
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
                    let message = message_for(&session.lock(), viewer);
                    if !send_message(&mut socket, &message).await {
                        return;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => return,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_line_parsing_ignores_subtypes() {
        let types = card_types_from_type_line("Legendary Creature \u{2014} Land Bear");
        assert_eq!(types, vec![CardType::Creature]);
        let land = card_types_from_type_line("Basic Land \u{2014} Forest");
        assert_eq!(land, vec![CardType::Land]);
        let ascii = card_types_from_type_line("Creature - Test Bear");
        assert_eq!(ascii, vec![CardType::Creature]);
    }
}
