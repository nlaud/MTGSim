//! Replay viewer session registry and API handlers.

use crate::{AppState, error_response};
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use mtg_cards::CardDatabase;
use mtg_core::{
    CardCatalog, Decision, DecisionRequest, FullView, Game, Phase, ReplayFile, SeatView,
    SimpleCatalog, Step,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const SESSION_TTL: Duration = Duration::from_secs(3600);

/// Response returned when a replay file is uploaded and a session is created.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct CreateReplayResponse {
    pub replay_id: String,
    pub player_count: usize,
    pub total_steps: usize,
}

/// One entry in the replay timeline.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct TimelineEntry {
    pub index: usize,
    pub turn: u32,
    pub phase: Phase,
    pub step: Step,
    pub active_seat: usize,
    pub deciding_seat: usize,
    pub label: String,
}

/// The game state view in a frame: full information or one seat's perspective.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(untagged)]
#[ts(export)]
pub enum ReplayFrameView {
    Full(FullView),
    Seat(SeatView),
}

/// Response returned for a single frame at a decision step.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct ReplayFrameResponse {
    pub at: usize,
    pub total_steps: usize,
    pub turn: u32,
    pub phase: Phase,
    pub step: Step,
    pub view: ReplayFrameView,
    pub decision_request: Option<DecisionRequest>,
}

/// Query parameters for fetching a replay frame.
#[derive(Debug, Deserialize)]
pub struct ReplayFrameQuery {
    pub at: Option<usize>,
    pub view: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayViewer {
    Full,
    Seat(usize),
}

/// Produces a concise label for a decision made in the game.
pub fn decision_label(decision: &Decision, game: &Game) -> String {
    match decision {
        Decision::Keep => "Keep hand".to_string(),
        Decision::Mulligan => "Mulligan".to_string(),
        Decision::LondonMulliganBottom { card_ids } => {
            format!("Bottom {} cards", card_ids.len())
        }
        Decision::CancelCast => "Cancel cast".to_string(),
        Decision::PassPriority => "Pass priority".to_string(),
        Decision::PlayLand { group_id } => {
            format!("Play {}", game.group_name(*group_id))
        }
        Decision::CastSpell { group_id } => {
            format!("Cast {}", game.group_name(*group_id))
        }
        Decision::ActivateAbility { group_id, .. } => {
            format!("Activate {}", game.group_name(*group_id))
        }
        Decision::ChooseTargets { .. } => "Choose targets".to_string(),
        Decision::PayMana { auto } => {
            if *auto {
                "Auto pay mana".to_string()
            } else {
                "Pay mana".to_string()
            }
        }
        Decision::ChooseColorChoice { .. } => "Choose color".to_string(),
        Decision::ChooseFace { .. } => "Choose face".to_string(),
        Decision::DeclareAttackers { attacks } => {
            if attacks.is_empty() {
                "No attacks".to_string()
            } else {
                "Declare attackers".to_string()
            }
        }
        Decision::DeclareBlockers { blocks } => {
            if blocks.is_empty() {
                "No blocks".to_string()
            } else {
                "Declare blockers".to_string()
            }
        }
        Decision::AssignCombatDamage { .. } => "Assign combat damage".to_string(),
        Decision::Discard { card_ids } => {
            format!("Discard {} cards", card_ids.len())
        }
        Decision::CreateTokens { .. } => "Create tokens".to_string(),
        Decision::MoveObjects { .. } => "Move objects".to_string(),
        Decision::SetLife { .. } => "Set life".to_string(),
        Decision::OrderTriggers { .. } => "Order triggers".to_string(),
        Decision::ChooseReplacement { .. } => "Choose replacement".to_string(),
        Decision::ChooseModes { .. } => "Choose modes".to_string(),
        Decision::ChooseX { x_value } => format!("Choose X = {x_value}"),
        Decision::ChooseSacrifice { .. } => "Sacrifice permanents".to_string(),
        Decision::ChooseCrew { .. } => "Crew vehicle".to_string(),
        Decision::ChooseOptional { accept } => {
            if *accept {
                "Accept trigger".to_string()
            } else {
                "Decline trigger".to_string()
            }
        }
        Decision::PayWard { pay } => {
            if *pay {
                "Pay ward".to_string()
            } else {
                "Decline ward".to_string()
            }
        }
        Decision::PayUnless { pay } => {
            if *pay {
                "Pay cost".to_string()
            } else {
                "Decline cost".to_string()
            }
        }
        Decision::ChooseLegend { .. } => "Legend rule choice".to_string(),
        Decision::ChooseCopy { .. } => "Choose copy".to_string(),
        Decision::StartRecording => "Start recording".to_string(),
        Decision::StopRecording => "Stop recording".to_string(),
        Decision::RepeatRecorded { times } => format!("Repeat {times} times"),
    }
}

/// An active in-memory replay session with timeline and periodic checkpoints.
pub struct ReplaySession {
    pub id: String,
    pub replay: ReplayFile,
    pub player_count: usize,
    pub total_steps: usize,
    pub timeline: Vec<TimelineEntry>,
    pub checkpoints: Mutex<BTreeMap<usize, Game>>,
    pub last_accessed: Mutex<Instant>,
}

impl ReplaySession {
    pub fn new(
        id: String,
        file: ReplayFile,
        catalog: Arc<dyn CardCatalog>,
    ) -> Result<Self, String> {
        let total_steps = file.decisions.len();
        let player_count = file.config.player_count;
        let mut game = Game::new(file.config.clone(), file.decks.clone(), file.seed, catalog)
            .map_err(|e| format!("Game initialization failed: {e}"))?;
        game.advance();

        let mut checkpoints = BTreeMap::new();
        checkpoints.insert(0, game.clone());

        let mut timeline = Vec::with_capacity(total_steps);

        for (k, decision) in file.decisions.iter().enumerate() {
            let deciding_seat = game
                .pending_request
                .as_ref()
                .and_then(|r| r.seat())
                .unwrap_or(game.active_player);
            let label = decision_label(decision, &game);
            timeline.push(TimelineEntry {
                index: k,
                turn: game.turn_number,
                phase: game.phase,
                step: game.step,
                active_seat: game.active_player,
                deciding_seat,
                label,
            });

            game.submit(decision.clone())
                .map_err(|e| format!("Invalid decision at step {k}: {e}"))?;
            game.advance();

            if (k + 1) % 64 == 0 {
                checkpoints.insert(k + 1, game.clone());
            }
        }

        Ok(Self {
            id,
            replay: file,
            player_count,
            total_steps,
            timeline,
            checkpoints: Mutex::new(checkpoints),
            last_accessed: Mutex::new(Instant::now()),
        })
    }

    /// Reconstructs the exact game state after `at` decisions have been submitted.
    pub fn get_frame(&self, at: usize) -> Result<Game, String> {
        if at > self.total_steps {
            return Err(format!(
                "Step index {at} exceeds total steps {}",
                self.total_steps
            ));
        }

        let checkpoints = self
            .checkpoints
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (&checkpoint_step, checkpoint_game) = checkpoints
            .range(..=at)
            .next_back()
            .ok_or_else(|| "No checkpoint available".to_string())?;

        let mut game = checkpoint_game.clone();
        drop(checkpoints);

        for i in checkpoint_step..at {
            game.submit(self.replay.decisions[i].clone())
                .map_err(|e| format!("Decision error at step {i}: {e}"))?;
            game.advance();
        }
        Ok(game)
    }
}

/// Registry of all active replay sessions.
#[derive(Clone, Default)]
pub struct ReplayRegistry {
    sessions: Arc<Mutex<HashMap<String, Arc<ReplaySession>>>>,
    counter: Arc<AtomicU64>,
}

impl ReplayRegistry {
    pub fn insert(&self, session: ReplaySession) -> String {
        let id = session.id.clone();
        let now = Instant::now();
        let mut map = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        map.retain(|_, s| {
            let last = s
                .last_accessed
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            now.duration_since(*last) < SESSION_TTL
        });
        map.insert(id.clone(), Arc::new(session));
        id
    }

    pub fn get(&self, id: &str) -> Option<Arc<ReplaySession>> {
        let mut map = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        let is_expired = if let Some(session) = map.get(id) {
            let last = session
                .last_accessed
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            last.elapsed() > SESSION_TTL
        } else {
            return None;
        };

        if is_expired {
            map.remove(id);
            None
        } else {
            let session = map.get(id)?;
            *session
                .last_accessed
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = Instant::now();
            Some(Arc::clone(session))
        }
    }

    pub fn next_id(&self) -> String {
        let n = self.counter.fetch_add(1, Ordering::Relaxed);
        let nanos = now_nanos();
        format!("rep_{:x}{:03x}", nanos & 0xffff_ffff_ffff, n & 0xfff)
    }
}

fn now_nanos() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Builds a catalog of the card ids from the card database.
pub fn build_catalog(
    db: &CardDatabase,
    card_ids: &BTreeSet<String>,
) -> Result<SimpleCatalog, String> {
    let mut catalog = SimpleCatalog::new();
    for id in card_ids {
        let (def, _status) = db
            .get_or_parse_card_def(id)
            .map_err(|e| format!("Card lookup failed: {e}"))?;
        catalog.add(def);
    }
    Ok(catalog)
}

/// Handles `POST /api/replays` with a JSON `ReplayFile` body.
pub async fn handle_replay_create(
    State(state): State<AppState>,
    Json(file): Json<ReplayFile>,
) -> Response {
    if file.format_version != 1 {
        return error_response(StatusCode::BAD_REQUEST, "Unsupported replay format version");
    }
    if file.config.player_count < 2 || file.config.player_count > 4 {
        return error_response(
            StatusCode::BAD_REQUEST,
            "Player count must be between 2 and 4",
        );
    }
    if file.decks.len() != file.config.player_count {
        return error_response(
            StatusCode::BAD_REQUEST,
            "Deck count does not match player count",
        );
    }

    let worker_state = state.clone();
    let id = state.replays.next_id();
    let id_clone = id.clone();
    let built = tokio::task::spawn_blocking(move || -> Result<ReplaySession, String> {
        let ids: BTreeSet<String> = file.decks.iter().flatten().cloned().collect();
        let catalog: Arc<dyn CardCatalog> = Arc::new(build_catalog(&worker_state.db, &ids)?);
        ReplaySession::new(id_clone, file, catalog)
    })
    .await;

    match built {
        Ok(Ok(session)) => {
            let player_count = session.player_count;
            let total_steps = session.total_steps;
            let replay_id = state.replays.insert(session);
            (
                StatusCode::CREATED,
                Json(CreateReplayResponse {
                    replay_id,
                    player_count,
                    total_steps,
                }),
            )
                .into_response()
        }
        Ok(Err(err)) => error_response(StatusCode::BAD_REQUEST, &err),
        Err(_) => error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Replay session creation failed",
        ),
    }
}

/// Handles `GET /api/replays/{id}/timeline`.
pub async fn handle_replay_timeline(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    let Some(session) = state.replays.get(&id) else {
        return error_response(StatusCode::NOT_FOUND, "Replay session not found");
    };

    Json(&session.timeline).into_response()
}

/// Handles `GET /api/replays/{id}/frame?at=<k>&view=full|<seat>`.
pub async fn handle_replay_frame(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Query(query): Query<ReplayFrameQuery>,
) -> Response {
    let Some(session) = state.replays.get(&id) else {
        return error_response(StatusCode::NOT_FOUND, "Replay session not found");
    };

    let at = match query.at {
        Some(at) if at <= session.total_steps => at,
        Some(_) => {
            return error_response(StatusCode::BAD_REQUEST, "Step index out of range");
        }
        None => 0,
    };

    let viewer = match query.view.as_deref().unwrap_or("full") {
        "full" => ReplayViewer::Full,
        s => match s.parse::<usize>() {
            Ok(seat) if seat < session.player_count => ReplayViewer::Seat(seat),
            _ => return error_response(StatusCode::BAD_REQUEST, "Invalid view parameter"),
        },
    };

    let game = match session.get_frame(at) {
        Ok(g) => g,
        Err(e) => return error_response(StatusCode::INTERNAL_SERVER_ERROR, &e),
    };

    let (view, decision_request) = match viewer {
        ReplayViewer::Full => (
            ReplayFrameView::Full(game.full_view()),
            game.pending_request.clone(),
        ),
        ReplayViewer::Seat(seat) => {
            let req = if game.pending_request.as_ref().and_then(|r| r.seat()) == Some(seat) {
                game.pending_request.clone()
            } else {
                None
            };
            (ReplayFrameView::Seat(game.seat_view(seat)), req)
        }
    };

    let response = ReplayFrameResponse {
        at,
        total_steps: session.total_steps,
        turn: game.turn_number,
        phase: game.phase,
        step: game.step,
        view,
        decision_request,
    };

    Json(response).into_response()
}
