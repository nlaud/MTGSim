//! Run folders and uploaded packs: listing games with filters and opening one as a replay session.
//!
//! A run is a folder in the server's runs directory with a `replays.mtgpack` file, written by the
//! batch runner. An uploaded pack is held in memory for a while. Both use the same paged game list,
//! so the list stays fast for a run of 100,000 games: the index is in memory and only one page of
//! entries leaves the server.

use crate::replays::{CreateReplayResponse, ReplaySession, build_catalog};
use crate::run_jobs::RunProgress;
use crate::{AppState, error_response};
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Json, Response};
use mtg_core::{CardCatalog, ReplayFile};
use mtg_replay::{PackReader, ReplayMeta};
use mtg_sim::output::SUMMARY_FILE;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The pack file name inside a run folder.
pub const RUN_PACK_FILE: &str = "replays.mtgpack";
const PACK_TTL: Duration = Duration::from_secs(3600);
const DEFAULT_PAGE_LIMIT: usize = 50;
const MAX_PAGE_LIMIT: usize = 500;

/// One run folder in the runs directory.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct RunSummary {
    pub name: String,
    /// Milliseconds since the Unix epoch: the date of the pack file.
    #[ts(type = "number")]
    pub date: u64,
    /// Games played in the run, from `summary.json`, else the kept games. While the server plays
    /// the run, the games it is asked to play.
    #[ts(type = "number")]
    pub games: u64,
    #[ts(type = "number")]
    pub kept_games: u64,
    pub decks: usize,
    pub player_count: usize,
    pub bots: Vec<String>,
    /// The run has no `summary.json` and the server does not play it: another process plays it,
    /// or it ended before it wrote its summary.
    pub unfinished: bool,
    /// The run was stopped before it played all its games.
    pub stopped: bool,
    /// Set while the server plays the run.
    pub progress: Option<RunProgress>,
}

/// The run header and index size of one pack, from a run folder or an upload.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct PackInfo {
    /// Set for an uploaded pack: the id to list and open its games.
    pub pack_id: Option<String>,
    /// Set for a run folder.
    pub run: Option<String>,
    pub engine_version: String,
    pub player_count: usize,
    #[ts(type = "number")]
    pub game_count: u64,
    /// Number of cards of each deck of the run's deck table.
    pub deck_sizes: Vec<usize>,
    /// The name of each deck of the run's deck table. Empty for a pack written without names.
    #[serde(default)]
    pub deck_names: Vec<String>,
    pub bot_names: Vec<String>,
    /// The pack lost its index (a run cut short): the games found are listed.
    pub truncated: bool,
    pub truncation_reason: Option<String>,
}

/// One game of the paged list.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct GameListEntry {
    #[ts(type = "number")]
    pub game: u64,
    #[ts(type = "number")]
    pub seed: u64,
    pub decks: Vec<u32>,
    pub bots: Vec<String>,
    pub placements: Vec<u8>,
    pub starting_player: u8,
    pub turns: u32,
    pub decisions: u32,
    pub mulligans: Vec<u32>,
    pub capped: bool,
    pub engine_error: bool,
}

impl From<&ReplayMeta> for GameListEntry {
    fn from(m: &ReplayMeta) -> Self {
        Self {
            game: m.game,
            seed: m.seed,
            decks: m.decks.clone(),
            bots: m.bots.clone(),
            placements: m.placements.clone(),
            starting_player: m.starting_player,
            turns: m.turns,
            decisions: m.decisions,
            mulligans: m.mulligans.clone(),
            capped: m.capped,
            engine_error: m.engine_error,
        }
    }
}

/// One page of the games that match a filter.
#[derive(Debug, Clone, Serialize, Deserialize, ts_rs::TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename_all = "camelCase")]
pub struct GamePage {
    /// Games that match the filter, over all pages.
    #[ts(type = "number")]
    pub total: u64,
    #[ts(type = "number")]
    pub offset: u64,
    pub limit: usize,
    pub games: Vec<GameListEntry>,
}

/// Query of the paged game list.
#[derive(Debug, Default, Deserialize)]
pub struct GamesQuery {
    /// A seat number (from 0) that won, or `none` for games without one winner.
    pub winner: Option<String>,
    pub turns_min: Option<u32>,
    pub turns_max: Option<u32>,
    pub capped: Option<bool>,
    /// A deck of the run's deck table that one of the seats played.
    pub deck: Option<u32>,
    /// A deck that another seat played against `deck`: the games of one matchup.
    pub vs: Option<u32>,
    pub offset: Option<usize>,
    pub limit: Option<usize>,
}

/// The seat that won, when exactly one seat has the first place.
fn sole_winner(placements: &[u8]) -> Option<usize> {
    let mut winners = placements.iter().enumerate().filter(|(_, p)| **p == 1);
    let first = winners.next()?;
    winners.next().is_none().then_some(first.0)
}

/// Whether a seat other than one seat of `deck` played `vs`. A mirror needs the deck twice.
fn plays_against(decks: &[u32], deck: Option<u32>, vs: u32) -> bool {
    let count = |d: u32| decks.iter().filter(|&&x| x == d).count();
    match deck {
        Some(d) if d == vs => count(vs) >= 2,
        _ => count(vs) >= 1,
    }
}

#[derive(Clone, Copy)]
enum WinnerFilter {
    Any,
    Seat(usize),
    Nobody,
}

fn matches_filter(meta: &ReplayMeta, query: &GamesQuery, winner: WinnerFilter) -> bool {
    if query.turns_min.is_some_and(|m| meta.turns < m)
        || query.turns_max.is_some_and(|m| meta.turns > m)
        || query.capped.is_some_and(|c| meta.capped != c)
        || query.deck.is_some_and(|d| !meta.decks.contains(&d))
        || query
            .vs
            .is_some_and(|v| !plays_against(&meta.decks, query.deck, v))
    {
        return false;
    }
    match winner {
        WinnerFilter::Any => true,
        WinnerFilter::Seat(seat) => sole_winner(&meta.placements) == Some(seat),
        WinnerFilter::Nobody => sole_winner(&meta.placements).is_none(),
    }
}

/// Pages through the index of a pack with the filters of the query.
pub fn page_games(pack: &PackReader, query: &GamesQuery) -> Result<GamePage, String> {
    let winner = match query.winner.as_deref() {
        None | Some("") | Some("any") => WinnerFilter::Any,
        Some("none") => WinnerFilter::Nobody,
        Some(s) => WinnerFilter::Seat(
            s.parse::<usize>()
                .map_err(|_| "Invalid winner filter".to_string())?,
        ),
    };
    let offset = query.offset.unwrap_or(0);
    let limit = query
        .limit
        .unwrap_or(DEFAULT_PAGE_LIMIT)
        .clamp(1, MAX_PAGE_LIMIT);
    let mut total = 0u64;
    let mut games = Vec::with_capacity(limit);
    for meta in pack.index() {
        if !matches_filter(meta, query, winner) {
            continue;
        }
        if total as usize >= offset && games.len() < limit {
            games.push(GameListEntry::from(meta));
        }
        total += 1;
    }
    Ok(GamePage {
        total,
        offset: offset as u64,
        limit,
        games,
    })
}

/// The header facts of a pack, for a run folder or an upload.
pub fn pack_info(pack: &PackReader, pack_id: Option<String>, run: Option<String>) -> PackInfo {
    let header = pack.header();
    PackInfo {
        pack_id,
        run,
        engine_version: header.engine_version.clone(),
        player_count: header.format_config.player_count,
        game_count: pack.record_count() as u64,
        deck_sizes: header.deck_table.iter().map(Vec::len).collect(),
        deck_names: header.deck_names.clone(),
        bot_names: header.bot_names.clone(),
        truncated: pack.is_truncated(),
        truncation_reason: pack.truncation_reason().map(str::to_string),
    }
}

/// Uploaded packs and the packs of run folders, opened once and shared.
#[derive(Clone, Default)]
pub struct PackRegistry {
    uploaded: Arc<Mutex<HashMap<String, UploadedPack>>>,
    runs: Arc<Mutex<HashMap<String, RunPack>>>,
    counter: Arc<AtomicU64>,
}

/// An uploaded pack and when it was last used.
type UploadedPack = (Arc<PackReader>, Instant);

struct RunPack {
    modified: SystemTime,
    len: u64,
    pack: Arc<PackReader>,
}

impl PackRegistry {
    /// Keeps an uploaded pack and returns its id.
    pub fn insert_uploaded(&self, pack: PackReader) -> String {
        let n = self.counter.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let id = format!("pack_{:x}{:03x}", nanos & 0xffff_ffff_ffff, n & 0xfff);
        let now = Instant::now();
        let mut map = self.uploaded.lock().unwrap_or_else(PoisonError::into_inner);
        map.retain(|_, (_, last)| now.duration_since(*last) < PACK_TTL);
        map.insert(id.clone(), (Arc::new(pack), now));
        id
    }

    pub fn get_uploaded(&self, id: &str) -> Option<Arc<PackReader>> {
        let mut map = self.uploaded.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = map.get_mut(id)?;
        if entry.1.elapsed() > PACK_TTL {
            map.remove(id);
            return None;
        }
        entry.1 = Instant::now();
        Some(Arc::clone(&entry.0))
    }

    /// Drops the open pack of a run folder, before the folder is deleted.
    pub fn forget_run(&self, name: &str) {
        self.runs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(name);
    }

    /// The pack of a run folder, reopened when the file changed on disk.
    fn run_pack(&self, path: &Path, name: &str) -> Result<Arc<PackReader>, String> {
        let meta = std::fs::metadata(path).map_err(|e| format!("Run pack not readable: {e}"))?;
        let modified = meta.modified().unwrap_or(UNIX_EPOCH);
        let mut map = self.runs.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(cached) = map.get(name)
            && cached.modified == modified
            && cached.len == meta.len()
        {
            return Ok(Arc::clone(&cached.pack));
        }
        let pack = Arc::new(PackReader::open(path).map_err(|e| format!("Invalid run pack: {e}"))?);
        map.insert(
            name.to_string(),
            RunPack {
                modified,
                len: meta.len(),
                pack: Arc::clone(&pack),
            },
        );
        Ok(pack)
    }
}

/// Whether a run name is one plain folder name: it can never leave the runs directory.
pub fn valid_run_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && name.len() <= 200
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
}

/// The pack path of a run, when the name is valid and the folder is inside the runs directory.
fn run_pack_path(runs_dir: &Path, name: &str) -> Result<PathBuf, Box<Response>> {
    if !valid_run_name(name) {
        return Err(Box::new(error_response(
            StatusCode::BAD_REQUEST,
            "Invalid run name",
        )));
    }
    let path = runs_dir.join(name).join(RUN_PACK_FILE);
    let inside = match (path.canonicalize(), runs_dir.canonicalize()) {
        (Ok(p), Ok(root)) => p.starts_with(root),
        _ => false,
    };
    if !inside {
        return Err(Box::new(error_response(
            StatusCode::NOT_FOUND,
            "Run not found",
        )));
    }
    Ok(path)
}

fn millis(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Games played and whether the run stopped early, from the run's `summary.json`.
fn summary_facts(run_dir: &Path) -> Option<(u64, bool)> {
    let text = std::fs::read_to_string(run_dir.join(SUMMARY_FILE)).ok()?;
    let json: serde_json::Value = serde_json::from_str(&text).ok()?;
    let played = json.get("stats")?.get("games")?.as_u64()?;
    let stopped = json
        .get("run")
        .and_then(|r| r.get("stopped"))
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    Some((played, stopped))
}

fn list_runs(state: &AppState) -> Vec<RunSummary> {
    let Ok(entries) = std::fs::read_dir(&state.options.runs_dir) else {
        return Vec::new();
    };
    let mut runs = Vec::new();
    for entry in entries.flatten() {
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if !valid_run_name(&name) {
            continue;
        }
        let dir = entry.path();
        if let Some(active) = state.run_jobs.active(&name) {
            runs.push(RunSummary {
                date: millis(active.started_at),
                games: active.progress.total,
                kept_games: 0,
                decks: active.decks,
                player_count: active.players,
                bots: active.bots,
                unfinished: false,
                stopped: false,
                progress: Some(active.progress),
                name,
            });
            continue;
        }
        let pack_path = dir.join(RUN_PACK_FILE);
        let Ok(file_meta) = std::fs::metadata(&pack_path) else {
            continue;
        };
        let Ok(pack) = state.packs.run_pack(&pack_path, &name) else {
            continue;
        };
        let kept = pack.record_count() as u64;
        let summary = summary_facts(&dir);
        runs.push(RunSummary {
            date: millis(file_meta.modified().unwrap_or(UNIX_EPOCH)),
            games: summary.map_or(kept, |(played, _)| played),
            unfinished: summary.is_none(),
            stopped: summary.is_some_and(|(_, stopped)| stopped),
            progress: None,
            kept_games: kept,
            decks: pack.header().deck_table.len(),
            player_count: pack.header().format_config.player_count,
            bots: pack.header().bot_names.clone(),
            name,
        });
    }
    runs.sort_by(|a, b| b.date.cmp(&a.date).then_with(|| a.name.cmp(&b.name)));
    runs
}

/// `GET /api/runs`: the runs in the runs directory, newest first.
pub async fn handle_runs_list(State(state): State<AppState>) -> Response {
    match tokio::task::spawn_blocking(move || list_runs(&state)).await {
        Ok(runs) => Json(runs).into_response(),
        Err(_) => error_response(StatusCode::INTERNAL_SERVER_ERROR, "Listing runs failed"),
    }
}

async fn open_run(state: &AppState, name: String) -> Result<Arc<PackReader>, Box<Response>> {
    let path = run_pack_path(&state.options.runs_dir, &name)?;
    let packs = state.packs.clone();
    match tokio::task::spawn_blocking(move || packs.run_pack(&path, &name)).await {
        Ok(Ok(pack)) => Ok(pack),
        Ok(Err(e)) => Err(Box::new(error_response(StatusCode::BAD_REQUEST, &e))),
        Err(_) => Err(Box::new(error_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Opening the run failed",
        ))),
    }
}

fn uploaded(state: &AppState, id: &str) -> Result<Arc<PackReader>, Box<Response>> {
    state
        .packs
        .get_uploaded(id)
        .ok_or_else(|| Box::new(error_response(StatusCode::NOT_FOUND, "Pack not found")))
}

/// `GET /api/runs/{run}`: the header of one run.
pub async fn handle_run_info(
    State(state): State<AppState>,
    AxumPath(run): AxumPath<String>,
) -> Response {
    match open_run(&state, run.clone()).await {
        Ok(pack) => Json(pack_info(&pack, None, Some(run))).into_response(),
        Err(r) => *r,
    }
}

fn games_response(pack: &PackReader, query: &GamesQuery) -> Response {
    match page_games(pack, query) {
        Ok(page) => Json(page).into_response(),
        Err(e) => error_response(StatusCode::BAD_REQUEST, &e),
    }
}

/// `GET /api/runs/{run}/games`: one filtered page of the run's games.
pub async fn handle_run_games(
    State(state): State<AppState>,
    AxumPath(run): AxumPath<String>,
    Query(query): Query<GamesQuery>,
) -> Response {
    match open_run(&state, run).await {
        Ok(pack) => games_response(&pack, &query),
        Err(r) => *r,
    }
}

/// `POST /api/runs/{run}/games/{n}/open`: a replay session of one game of the run.
pub async fn handle_run_game_open(
    State(state): State<AppState>,
    AxumPath((run, game)): AxumPath<(String, u64)>,
) -> Response {
    match open_run(&state, run).await {
        Ok(pack) => open_pack_game(state, pack, game).await,
        Err(r) => *r,
    }
}

/// `GET /api/packs/{id}`: the header of an uploaded pack.
pub async fn handle_pack_info(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
) -> Response {
    match uploaded(&state, &id) {
        Ok(pack) => Json(pack_info(&pack, Some(id), None)).into_response(),
        Err(r) => *r,
    }
}

/// `GET /api/packs/{id}/games`: one filtered page of an uploaded pack's games.
pub async fn handle_pack_games(
    State(state): State<AppState>,
    AxumPath(id): AxumPath<String>,
    Query(query): Query<GamesQuery>,
) -> Response {
    match uploaded(&state, &id) {
        Ok(pack) => games_response(&pack, &query),
        Err(r) => *r,
    }
}

/// `POST /api/packs/{id}/games/{n}/open`: a replay session of one game of an uploaded pack.
pub async fn handle_pack_game_open(
    State(state): State<AppState>,
    AxumPath((id, game)): AxumPath<(String, u64)>,
) -> Response {
    match uploaded(&state, &id) {
        Ok(pack) => open_pack_game(state, pack, game).await,
        Err(r) => *r,
    }
}

async fn open_pack_game(state: AppState, pack: Arc<PackReader>, game: u64) -> Response {
    let file = match tokio::task::spawn_blocking(move || pack.game_by_id(game)).await {
        Ok(Ok(file)) => file,
        Ok(Err(mtg_replay::ReplayError::GameNotFound(_))) => {
            return error_response(StatusCode::NOT_FOUND, "Game not found in the pack");
        }
        Ok(Err(e)) => return error_response(StatusCode::BAD_REQUEST, &e.to_string()),
        Err(_) => {
            return error_response(StatusCode::INTERNAL_SERVER_ERROR, "Reading the game failed");
        }
    };
    create_session(state, file).await
}

/// Checks a replay file and starts a session for it. Answers 201 with the session.
pub async fn create_session(state: AppState, file: ReplayFile) -> Response {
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

    let id = state.replays.next_id();
    let worker_state = state.clone();
    let built = tokio::task::spawn_blocking(move || -> Result<ReplaySession, String> {
        let ids: BTreeSet<String> = file.decks.iter().flatten().cloned().collect();
        let catalog: Arc<dyn CardCatalog> = Arc::new(build_catalog(&worker_state.db, &ids)?);
        ReplaySession::new(id, file, catalog)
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
