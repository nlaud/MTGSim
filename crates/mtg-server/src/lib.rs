//! MTGSim local server router and API handlers.

pub mod games;
pub mod replays;
pub mod run_jobs;
pub mod runs;
pub mod types;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Path as AxumPath, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Json, Response};
use axum::routing::{get, post};
use mtg_cards::{
    BulkImporter, CardDatabase, DeckStore, DownloadProgress, ScryfallClient, UpdatePhase,
    parse_decklist, validate_deck,
};
pub use replays::{CreateReplayResponse, ReplayFrameResponse, ReplayFrameView, TimelineEntry};
use serde::Deserialize;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tower_http::services::{ServeDir, ServeFile};
use tower_http::set_header::SetResponseHeader;
pub use types::*;

/// The largest replay or pack upload: a pack of a large run is a few hundred megabytes.
const MAX_UPLOAD_BYTES: usize = 1024 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ServerOptions {
    pub web_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub data_dir: PathBuf,
    pub scryfall_api_base: Option<String>,
    /// The only folder the server opens runs from.
    pub runs_dir: PathBuf,
}

impl Default for ServerOptions {
    fn default() -> Self {
        Self {
            web_dir: PathBuf::from("apps/web/dist"),
            cache_dir: PathBuf::from(".cache"),
            data_dir: PathBuf::from("data"),
            scryfall_api_base: None,
            runs_dir: PathBuf::from("runs"),
        }
    }
}

pub struct StatusState {
    pub is_updating: bool,
    pub phase: UpdatePhase,
    pub current_file: Option<String>,
    pub bytes_done: u64,
    pub bytes_total: Option<u64>,
    pub file_index: usize,
    pub file_count: usize,
    pub last_error: Option<String>,
}

#[derive(Clone)]
pub struct AppState {
    pub options: ServerOptions,
    pub db: CardDatabase,
    pub deck_store: Arc<DeckStore>,
    pub scryfall_client: ScryfallClient,
    pub status: Arc<Mutex<StatusState>>,
    pub games: games::GameRegistry,
    pub replays: replays::ReplayRegistry,
    pub packs: runs::PackRegistry,
    pub run_jobs: run_jobs::RunJobs,
}

/// A JSON error body with the given status.
pub(crate) fn error_response(status: StatusCode, message: &str) -> Response {
    (status, Json(serde_json::json!({"error": message}))).into_response()
}

pub fn app(web_dir: &Path) -> Router {
    let options = ServerOptions {
        web_dir: web_dir.to_path_buf(),
        ..Default::default()
    };
    app_with_options(options)
}

pub fn app_with_options(options: ServerOptions) -> Router {
    let db_path = options.cache_dir.join("cards.sqlite");
    let db = CardDatabase::open(&db_path).expect("failed to open cards database");
    let deck_store = Arc::new(DeckStore::new(&options.data_dir));
    let scryfall_client = ScryfallClient::new(options.scryfall_api_base.as_deref());

    let status = Arc::new(Mutex::new(StatusState {
        is_updating: false,
        phase: UpdatePhase::Downloading,
        current_file: None,
        bytes_done: 0,
        bytes_total: None,
        file_index: 0,
        file_count: 0,
        last_error: None,
    }));

    let state = AppState {
        options: options.clone(),
        db,
        deck_store,
        scryfall_client,
        status,
        games: games::GameRegistry::default(),
        replays: replays::ReplayRegistry::default(),
        packs: runs::PackRegistry::default(),
        run_jobs: run_jobs::RunJobs::default(),
    };

    // Card data from an older import version is rebuilt from the cached bulk files, with no network.
    if BulkImporter::new(&state.scryfall_client, &state.db, &options.cache_dir)
        .needs_local_rebuild()
    {
        start_local_rebuild(&state);
    }

    let index_file = options.web_dir.join("index.html");
    // The browser asks whether a file changed before it uses its copy, so an updated app shows at
    // once.
    let static_service = SetResponseHeader::overriding(
        ServeDir::new(&options.web_dir).fallback(ServeFile::new(index_file)),
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache"),
    );

    let api_router = Router::new()
        .route("/cards/status", get(handle_cards_status))
        .route("/cards/update", post(handle_cards_update))
        .route("/cards/search", get(handle_cards_search))
        .route("/cards/lookup", post(handle_cards_lookup))
        .route("/cards/{oracle_id}", get(handle_card_detail))
        .route("/tokens/art", post(handle_token_art))
        .route("/decks/validate", post(handle_decks_validate))
        .route("/decks", get(handle_decks_list).post(handle_deck_create))
        .route(
            "/decks/{slug}",
            get(handle_deck_get)
                .put(handle_deck_save)
                .delete(handle_deck_delete),
        )
        .route("/decks/{slug}/duplicate", post(handle_deck_duplicate))
        .route("/games", post(games::handle_game_create))
        .route("/games/replay", post(games::handle_game_replay_start))
        .route("/games/{id}/replay", get(games::handle_game_replay_file))
        .route("/games/{id}/ws", get(games::handle_game_ws))
        .route(
            "/replays",
            post(replays::handle_replay_create).layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES)),
        )
        .route("/replays/{id}/file", get(replays::handle_replay_file))
        .route(
            "/replays/{id}/timeline",
            get(replays::handle_replay_timeline),
        )
        .route("/replays/{id}/frame", get(replays::handle_replay_frame))
        .route(
            "/runs",
            get(runs::handle_runs_list).post(run_jobs::handle_run_start),
        )
        .route(
            "/runs/{run}",
            get(runs::handle_run_info)
                .patch(run_jobs::handle_run_rename)
                .delete(run_jobs::handle_run_delete),
        )
        .route("/runs/{run}/status", get(run_jobs::handle_run_status))
        .route("/runs/{run}/stop", post(run_jobs::handle_run_stop))
        .route("/runs/{run}/games", get(runs::handle_run_games))
        .route(
            "/runs/{run}/games/{n}/open",
            post(runs::handle_run_game_open),
        )
        .route("/packs/{id}", get(runs::handle_pack_info))
        .route("/packs/{id}/games", get(runs::handle_pack_games))
        .route(
            "/packs/{id}/games/{n}/open",
            post(runs::handle_pack_game_open),
        )
        .route(
            "/images/{printing_id}/{face}/{size}",
            get(handle_card_image),
        )
        .with_state(state)
        .route("/version", get(handle_version))
        .route("/formats", get(handle_formats))
        .fallback(api_not_found);

    Router::new()
        .nest("/api", api_router)
        .fallback_service(static_service)
}

/// Rebuilds the card database from the cached bulk files on a background thread. The card data
/// status shows an update while it runs.
fn start_local_rebuild(state: &AppState) {
    if let Ok(mut guard) = state.status.lock() {
        guard.is_updating = true;
        guard.phase = UpdatePhase::Importing;
        guard.current_file = Some("Rebuilding the card database".to_string());
        guard.last_error = None;
    }
    let status = Arc::clone(&state.status);
    let client = state.scryfall_client.clone();
    let db = state.db.clone();
    let cache_dir = state.options.cache_dir.clone();
    std::thread::spawn(move || {
        let result = BulkImporter::new(&client, &db, &cache_dir).rebuild_from_local();
        if let Ok(mut guard) = status.lock() {
            guard.is_updating = false;
            guard.current_file = None;
            guard.last_error = result.err();
        }
    });
}

async fn api_not_found() -> StatusCode {
    StatusCode::NOT_FOUND
}

/// The formats a game can use, with their seat counts, life and deck rules.
async fn handle_formats() -> Json<Vec<mtg_cards::FormatInfo>> {
    Json(mtg_cards::FormatInfo::all())
}

async fn handle_version() -> Json<VersionResponse> {
    Json(VersionResponse {
        engine_version: mtg_core::ENGINE_VERSION,
    })
}

async fn handle_cards_status(State(state): State<AppState>) -> Json<CardStatusResponse> {
    let (is_updating, progress, last_error) = {
        let status_guard = state.status.lock().unwrap();
        let is_updating = status_guard.is_updating;
        let progress = if is_updating {
            Some(CardUpdateProgress {
                phase: status_guard.phase,
                bytes_done: status_guard.bytes_done,
                bytes_total: status_guard.bytes_total,
                file_index: status_guard.file_index,
                file_count: status_guard.file_count,
                current_file: status_guard.current_file.clone(),
            })
        } else {
            None
        };
        (is_updating, progress, status_guard.last_error.clone())
    };

    let db = state.db.clone();
    let (card_data_date, last_check_time, is_empty) = tokio::task::spawn_blocking(move || {
        let updated = db
            .get_meta("updated_at:default_cards")
            .ok()
            .flatten()
            .or_else(|| db.get_meta("updated_at:oracle_cards").ok().flatten());
        let date = updated.map(|ts| {
            if let Some((d, _)) = ts.split_once('T') {
                d.to_string()
            } else {
                ts
            }
        });
        let check = db.get_meta("last_check_time").ok().flatten();
        let empty = db.is_empty().unwrap_or(true);
        (date, check, empty)
    })
    .await
    .unwrap_or((None, None, true));

    let status_str = if is_updating {
        "updating"
    } else if is_empty {
        "none"
    } else {
        "ready"
    };

    Json(CardStatusResponse {
        state: status_str.to_string(),
        card_data_date,
        last_check_time,
        progress,
        last_error,
    })
}

async fn handle_cards_update(State(state): State<AppState>) -> StatusCode {
    {
        let mut status_guard = state.status.lock().unwrap();
        if status_guard.is_updating {
            return StatusCode::CONFLICT;
        }
        status_guard.is_updating = true;
        status_guard.phase = UpdatePhase::Downloading;
        status_guard.bytes_done = 0;
        status_guard.bytes_total = None;
        status_guard.file_index = 0;
        status_guard.file_count = 0;
        status_guard.current_file = None;
        status_guard.last_error = None;
    }

    let status_clone = Arc::clone(&state.status);
    let client = state.scryfall_client.clone();
    let db = state.db.clone();
    let cache_dir = state.options.cache_dir.clone();

    tokio::task::spawn_blocking(move || {
        let importer = BulkImporter::new(&client, &db, &cache_dir);
        let status_ref = Arc::clone(&status_clone);

        let on_progress = move |p: DownloadProgress| {
            if let Ok(mut guard) = status_ref.lock() {
                guard.phase = p.phase;
                guard.bytes_done = p.bytes_done;
                guard.bytes_total = p.bytes_total;
                guard.file_index = p.file_index;
                guard.file_count = p.file_count;
                guard.current_file = match p.phase {
                    UpdatePhase::Downloading => {
                        Some(format!("file {} of {}", p.file_index, p.file_count))
                    }
                    UpdatePhase::Importing => None,
                };
            }
        };

        match importer.update(on_progress) {
            Ok(_) => {
                if let Ok(mut guard) = status_clone.lock() {
                    guard.is_updating = false;
                    guard.last_error = None;
                }
            }
            Err(e) => {
                if let Ok(mut guard) = status_clone.lock() {
                    guard.is_updating = false;
                    guard.last_error = Some(e);
                }
            }
        }
    });

    StatusCode::ACCEPTED
}

async fn handle_decks_validate(
    State(state): State<AppState>,
    Json(payload): Json<ValidateDeckRequest>,
) -> impl IntoResponse {
    let db = state.db.clone();
    let report = tokio::task::spawn_blocking(move || {
        let parsed = parse_decklist(&payload.text);
        validate_deck(&parsed, payload.format, Some(&db))
    })
    .await
    .expect("validate task failed");

    Json(report)
}

async fn handle_card_detail(
    State(state): State<AppState>,
    AxumPath(oracle_id): AxumPath<String>,
) -> Response {
    let db = state.db.clone();
    let card_opt = tokio::task::spawn_blocking(move || db.get_card(&oracle_id))
        .await
        .expect("get card task failed")
        .unwrap_or(None);

    match card_opt {
        Some(card) => Json(card).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// Finds the printing whose art shows a token, from the token's definition.
async fn handle_token_art(
    State(state): State<AppState>,
    Json(token): Json<mtg_core::TokenDef>,
) -> Response {
    let db = state.db.clone();
    let found = tokio::task::spawn_blocking(move || db.find_token_printing(&token))
        .await
        .expect("token art task failed");
    match found {
        Ok(printing_id) => Json(TokenArtResponse { printing_id }).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct CardSearchQuery {
    #[serde(default)]
    q: String,
    limit: Option<usize>,
    /// The `Filter` of a card name choice as JSON (rule 201.4). Only names that it accepts
    /// are listed.
    filter: Option<String>,
}

async fn handle_cards_search(
    State(state): State<AppState>,
    Query(query): Query<CardSearchQuery>,
) -> Response {
    let db = state.db.clone();
    let limit = query.limit.unwrap_or(20).clamp(1, 50);
    let q = query.q;
    let filter = match query
        .filter
        .as_deref()
        .map(serde_json::from_str::<mtg_ir::Filter>)
    {
        None => None,
        Some(Ok(filter)) => Some(filter),
        Some(Err(e)) => return (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    };
    let res = tokio::task::spawn_blocking(move || db.search_card_names(&q, filter.as_ref(), limit))
        .await
        .expect("card search task failed");
    match res {
        Ok(items) => Json(items).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn handle_cards_lookup(
    State(state): State<AppState>,
    Json(payload): Json<LookupCardRequest>,
) -> Response {
    let db = state.db.clone();
    let client = state.scryfall_client.clone();

    let result = tokio::task::spawn_blocking(move || {
        if let Some(name) = &payload.name {
            let key = format!("name:{}", name.trim().to_lowercase());
            if db.is_miss(&key).unwrap_or(false) {
                return Ok(None);
            }
            match client.lookup_named(name) {
                Ok(Some(card)) => {
                    db.insert_card_json(&card).ok();
                    db.clear_miss(&key).ok();
                    Ok(Some(card))
                }
                Ok(None) => {
                    db.record_miss(&key).ok();
                    Ok(None)
                }
                Err(e) => Err(e),
            }
        } else if let (Some(set), Some(num)) = (&payload.set, &payload.number) {
            let key = format!(
                "setnum:{}:{}",
                set.trim().to_lowercase(),
                num.trim().to_lowercase()
            );
            if db.is_miss(&key).unwrap_or(false) {
                return Ok(None);
            }
            match client.lookup_set_number(set, num) {
                Ok(Some(card)) => {
                    db.insert_card_json(&card).ok();
                    db.clear_miss(&key).ok();
                    Ok(Some(card))
                }
                Ok(None) => {
                    db.record_miss(&key).ok();
                    Ok(None)
                }
                Err(e) => Err(e),
            }
        } else {
            Err("Must provide either 'name' or 'set' and 'number'".to_string())
        }
    })
    .await
    .expect("lookup task failed");

    match result {
        Ok(Some(card)) => Json(card).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(err) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": err})),
        )
            .into_response(),
    }
}

async fn handle_card_image(
    State(state): State<AppState>,
    AxumPath((printing_id, face, size)): AxumPath<(String, u32, String)>,
) -> Response {
    if size != "grid" && size != "display" && size != "art" {
        return StatusCode::BAD_REQUEST.into_response();
    }

    let db = state.db.clone();
    let client = state.scryfall_client.clone();
    let cache_dir = state.options.cache_dir.clone();
    let fake_base = state.options.scryfall_api_base.clone();

    let res = tokio::task::spawn_blocking(move || {
        let remote_url = match db.get_image_url(&printing_id, face, &size) {
            Ok(Some(u)) => u,
            _ => return Err(StatusCode::NOT_FOUND),
        };

        let timestamp = extract_image_timestamp(&remote_url);
        let images_dir = cache_dir.join("images");
        std::fs::create_dir_all(&images_dir).ok();

        let filename = format!("{printing_id}_{face}_{size}_{timestamp}.img");
        let cached_path = images_dir.join(filename);

        if let Ok(bytes) = std::fs::read(&cached_path) {
            return Ok(bytes);
        }

        if !is_allowed_image_url(&remote_url, fake_base.as_deref()) {
            return Err(StatusCode::FORBIDDEN);
        }

        // Download image
        match client.download_image_bytes(&remote_url) {
            Ok(bytes) => {
                store_cached_image(&images_dir, &cached_path, &bytes);
                Ok(bytes)
            }
            Err(_) => Err(StatusCode::BAD_GATEWAY),
        }
    })
    .await
    .expect("image task failed");

    match res {
        Ok(bytes) => {
            let content_type = image_content_type(&bytes);

            (
                StatusCode::OK,
                [
                    (header::CONTENT_TYPE, content_type),
                    (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
                ],
                bytes,
            )
                .into_response()
        }
        Err(status) => status.into_response(),
    }
}

/// Counts the temporary image files of this process, so that no two downloads share a name.
static TEMP_IMAGE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Returns a temporary file name that no other download uses. A clock reading is not enough:
/// two downloads that finish in the same clock tick would write one file and swap their
/// images in the cache.
fn temp_image_path(images_dir: &Path) -> PathBuf {
    let n = TEMP_IMAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
    images_dir.join(format!(".tmp-{}-{n}.img", std::process::id()))
}

/// Writes a downloaded image to its cache file. The bytes go to a file of their own first,
/// and the file moves into place whole, so a reader never sees a part of an image or the
/// bytes of another image.
fn store_cached_image(images_dir: &Path, cached_path: &Path, bytes: &[u8]) {
    let temp_path = temp_image_path(images_dir);
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp_path)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.flush()
        });
    if written.is_ok() && std::fs::rename(&temp_path, cached_path).is_ok() {
        return;
    }
    let _ = std::fs::remove_file(&temp_path);
}

/// Returns the media type of an image from its file signature.
/// Scryfall serves the `grid` and `display` sizes as WebP and the fallback sizes as JPEG.
fn image_content_type(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        "image/png"
    } else if bytes.len() >= 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

fn is_allowed_image_url(url_str: &str, fake_base: Option<&str>) -> bool {
    let lower = url_str.to_lowercase();
    if let Some(fake) = fake_base
        && lower.starts_with(&fake.to_lowercase())
    {
        return true;
    }
    if !lower.starts_with("https://") {
        return false;
    }
    if let Some(rest) = lower.strip_prefix("https://") {
        let host = rest
            .split('/')
            .next()
            .unwrap_or("")
            .split(':')
            .next()
            .unwrap_or("");
        if host == "scryfall.io" || host.ends_with(".scryfall.io") {
            return true;
        }
    }
    false
}

fn extract_image_timestamp(url_str: &str) -> String {
    if let Some((_, query)) = url_str.split_once('?') {
        let clean: String = query
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .collect();
        if !clean.is_empty() {
            return clean;
        }
    }
    "default".to_string()
}

async fn handle_decks_list(State(state): State<AppState>) -> Json<Vec<mtg_cards::DeckSummary>> {
    let store = Arc::clone(&state.deck_store);
    let db = state.db.clone();
    let summaries = tokio::task::spawn_blocking(move || store.list(Some(&db)).unwrap_or_default())
        .await
        .unwrap_or_default();
    Json(summaries)
}

async fn handle_deck_create(
    State(state): State<AppState>,
    Json(payload): Json<CreateDeckRequest>,
) -> Response {
    let store = Arc::clone(&state.deck_store);
    let db = state.db.clone();
    let result = tokio::task::spawn_blocking(move || {
        store.create(&payload.name, payload.format, &payload.text, Some(&db))
    })
    .await
    .expect("create task failed");

    match result {
        Ok(deck) => (StatusCode::CREATED, Json(deck)).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": e})),
        )
            .into_response(),
    }
}

async fn handle_deck_get(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
) -> Response {
    let store = Arc::clone(&state.deck_store);
    let result = tokio::task::spawn_blocking(move || store.get(&slug))
        .await
        .expect("get deck task failed");

    match result {
        Ok(Some(deck)) => Json(deck).into_response(),
        Ok(None) => StatusCode::NOT_FOUND.into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": e})),
        )
            .into_response(),
    }
}

async fn handle_deck_save(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
    Json(payload): Json<SaveDeckRequest>,
) -> Response {
    let store = Arc::clone(&state.deck_store);
    let db = state.db.clone();
    let result = tokio::task::spawn_blocking(move || {
        store.save(
            &slug,
            payload.name.as_deref(),
            payload.format,
            &payload.text,
            Some(&db),
        )
    })
    .await
    .expect("save deck task failed");

    match result {
        Ok(deck) => Json(deck).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": e})),
        )
            .into_response(),
    }
}

async fn handle_deck_duplicate(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
) -> Response {
    let store = Arc::clone(&state.deck_store);
    let db = state.db.clone();
    let result = tokio::task::spawn_blocking(move || store.duplicate(&slug, Some(&db)))
        .await
        .expect("duplicate deck task failed");

    match result {
        Ok(deck) => (StatusCode::CREATED, Json(deck)).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": e})),
        )
            .into_response(),
    }
}

async fn handle_deck_delete(
    State(state): State<AppState>,
    AxumPath(slug): AxumPath<String>,
) -> Response {
    let store = Arc::clone(&state.deck_store);
    let result = tokio::task::spawn_blocking(move || store.delete(&slug))
        .await
        .expect("delete deck task failed");

    match result {
        Ok(_) => StatusCode::NO_CONTENT.into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": e})),
        )
            .into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::Body;
    use axum::http::Request;
    use fake_scryfall::FakeScryfallServer;
    use http_body_util::BodyExt;
    use serde_json::Value;
    use std::fs;
    use tempfile::tempdir;
    use tower::ServiceExt;

    #[test]
    fn image_content_type_follows_the_file_signature() {
        assert_eq!(image_content_type(b"RIFF\0\0\0\0WEBPVP8 "), "image/webp");
        assert_eq!(
            image_content_type(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A]),
            "image/png"
        );
        assert_eq!(image_content_type(&[0xFF, 0xD8, 0xFF, 0xE0]), "image/jpeg");
    }

    #[test]
    fn temp_image_paths_never_repeat() {
        let dir = Path::new("images");
        let paths: std::collections::HashSet<PathBuf> =
            (0..1000).map(|_| temp_image_path(dir)).collect();
        assert_eq!(paths.len(), 1000);
    }

    #[test]
    fn concurrent_stores_keep_each_image_in_its_own_file() {
        let dir = tempdir().expect("cache dir");
        let handles: Vec<_> = (0..64u8)
            .map(|i| {
                let dir = dir.path().to_path_buf();
                std::thread::spawn(move || {
                    let bytes = vec![i; 4096 + usize::from(i)];
                    store_cached_image(&dir, &dir.join(format!("card-{i}.img")), &bytes);
                })
            })
            .collect();
        for handle in handles {
            handle.join().expect("store thread");
        }
        for i in 0..64u8 {
            let stored = fs::read(dir.path().join(format!("card-{i}.img"))).expect("stored image");
            assert_eq!(stored, vec![i; 4096 + usize::from(i)], "card {i}");
        }
        let leftovers = fs::read_dir(dir.path())
            .unwrap()
            .filter(|e| {
                e.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with(".tmp")
            })
            .count();
        assert_eq!(leftovers, 0);
    }

    #[tokio::test]
    async fn test_version_endpoint() {
        let temp_web = tempdir().expect("failed to create tempdir");
        let temp_cache = tempdir().expect("failed to create cache tempdir");
        let temp_data = tempdir().expect("failed to create data tempdir");
        fs::write(
            temp_web.path().join("index.html"),
            "<html><body>mtg</body></html>",
        )
        .expect("failed to write index.html");

        let opts = ServerOptions {
            web_dir: temp_web.path().to_path_buf(),
            cache_dir: temp_cache.path().to_path_buf(),
            data_dir: temp_data.path().to_path_buf(),
            scryfall_api_base: None,
            ..Default::default()
        };
        let app = app_with_options(opts);
        let request = Request::builder()
            .uri("/api/version")
            .body(Body::empty())
            .expect("failed to build request");

        let response = app
            .oneshot(request)
            .await
            .expect("failed to execute request");
        assert_eq!(response.status(), StatusCode::OK);

        let body_bytes = response
            .into_body()
            .collect()
            .await
            .expect("failed to read body")
            .to_bytes();
        let json: Value = serde_json::from_slice(&body_bytes).expect("invalid json response");
        assert_eq!(json["engineVersion"], mtg_core::ENGINE_VERSION);
    }

    #[tokio::test]
    async fn the_browser_checks_the_web_files_before_it_uses_its_copy() {
        let temp_web = tempdir().expect("failed to create tempdir");
        let temp_cache = tempdir().expect("failed to create cache tempdir");
        let temp_data = tempdir().expect("failed to create data tempdir");
        fs::write(temp_web.path().join("index.html"), "<html></html>")
            .expect("failed to write index.html");
        let app = app_with_options(ServerOptions {
            web_dir: temp_web.path().to_path_buf(),
            cache_dir: temp_cache.path().to_path_buf(),
            data_dir: temp_data.path().to_path_buf(),
            scryfall_api_base: None,
            ..Default::default()
        });
        for uri in ["/", "/decks/some-deck"] {
            let request = Request::builder()
                .uri(uri)
                .body(Body::empty())
                .expect("failed to build request");
            let response = app
                .clone()
                .oneshot(request)
                .await
                .expect("failed to execute request");
            assert_eq!(response.status(), StatusCode::OK, "{uri}");
            assert_eq!(
                response.headers()[header::CACHE_CONTROL],
                "no-cache",
                "{uri}"
            );
        }
    }

    #[tokio::test]
    async fn test_unknown_api_path_returns_404_not_html() {
        let temp_web = tempdir().expect("failed to create tempdir");
        let temp_cache = tempdir().expect("failed to create cache tempdir");
        let temp_data = tempdir().expect("failed to create data tempdir");
        let html_content = "<html><body>fallback index</body></html>";
        fs::write(temp_web.path().join("index.html"), html_content)
            .expect("failed to write index.html");

        let opts = ServerOptions {
            web_dir: temp_web.path().to_path_buf(),
            cache_dir: temp_cache.path().to_path_buf(),
            data_dir: temp_data.path().to_path_buf(),
            scryfall_api_base: None,
            ..Default::default()
        };
        let app = app_with_options(opts);
        let request = Request::builder()
            .uri("/api/unknown")
            .body(Body::empty())
            .expect("failed to build request");

        let response = app
            .oneshot(request)
            .await
            .expect("failed to execute request");
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn test_server_api_milestone_3_full_integration() {
        let fake_server = FakeScryfallServer::start(0)
            .await
            .expect("start fake server");
        let fake_base = fake_server.base_url();

        let temp_web = tempdir().expect("web dir");
        fs::write(temp_web.path().join("index.html"), "<html>web</html>").unwrap();

        let temp_cache = tempdir().expect("cache dir");
        let temp_data = tempdir().expect("data dir");

        let opts = ServerOptions {
            web_dir: temp_web.path().to_path_buf(),
            cache_dir: temp_cache.path().to_path_buf(),
            data_dir: temp_data.path().to_path_buf(),
            scryfall_api_base: Some(fake_base.clone()),
            ..Default::default()
        };

        let server_app = app_with_options(opts.clone());

        // 1. Initial status: none
        let req = Request::builder()
            .uri("/api/cards/status")
            .body(Body::empty())
            .unwrap();
        let res = server_app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["state"], "none");

        // 2. Trigger update
        let req = Request::builder()
            .method("POST")
            .uri("/api/cards/update")
            .body(Body::empty())
            .unwrap();
        let res = server_app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::ACCEPTED);

        // Wait for update to complete
        let mut ready = false;
        for _ in 0..50 {
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            let req = Request::builder()
                .uri("/api/cards/status")
                .body(Body::empty())
                .unwrap();
            let res = server_app.clone().oneshot(req).await.unwrap();
            let body = res.into_body().collect().await.unwrap().to_bytes();
            let json: Value = serde_json::from_slice(&body).unwrap();
            if json["state"] == "ready" {
                ready = true;
                assert!(json["cardDataDate"].is_string());
                break;
            }
        }
        assert!(ready, "Card status did not become ready");

        // 3. Decks validate
        let validate_body = serde_json::json!({
            "text": "4 Synthetic Bear\n1 Synthetic Knight",
            "format": "modern"
        });
        let req = Request::builder()
            .method("POST")
            .uri("/api/decks/validate")
            .header("Content-Type", "application/json")
            .body(Body::from(validate_body.to_string()))
            .unwrap();
        let res = server_app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json["totals"]["deckCount"], 5);

        // 4. Create and list deck
        let create_body = serde_json::json!({
            "name": "Integration Deck",
            "format": "modern",
            "text": "4 Synthetic Bear"
        });
        let req = Request::builder()
            .method("POST")
            .uri("/api/decks")
            .header("Content-Type", "application/json")
            .body(Body::from(create_body.to_string()))
            .unwrap();
        let res = server_app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::CREATED);

        let req = Request::builder()
            .uri("/api/decks")
            .body(Body::empty())
            .unwrap();
        let res = server_app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        let body = res.into_body().collect().await.unwrap().to_bytes();
        let json: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(json.as_array().unwrap().len(), 1);

        // 5. Image serving from cache/download
        let req = Request::builder()
            .uri("/api/images/11111111-1111-1111-1111-111111111111/0/grid")
            .body(Body::empty())
            .unwrap();
        let res = server_app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
        assert_eq!(res.headers()["content-type"], "image/png");

        // 5b. Many different images at once. Each answer must be its own image, and a second
        // request for it, now served from the cache, must return the same bytes.
        let mut uris = Vec::new();
        for digit in ['1', '2', '3'] {
            let id = |n: usize| digit.to_string().repeat(n);
            let id = format!("{}-{}-{}-{}-{}", id(8), id(4), id(4), id(4), id(12));
            for size in ["grid", "display", "art"] {
                uris.push(format!("/api/images/{id}/0/{size}"));
            }
        }
        let fetch_all = |app: Router, uris: Vec<String>| async move {
            let mut tasks = Vec::new();
            for uri in uris {
                let app = app.clone();
                tasks.push(tokio::spawn(async move {
                    let req = Request::builder().uri(&uri).body(Body::empty()).unwrap();
                    let res = app.oneshot(req).await.unwrap();
                    assert_eq!(res.status(), StatusCode::OK, "{uri}");
                    res.into_body().collect().await.unwrap().to_bytes()
                }));
            }
            let mut out = Vec::new();
            for task in tasks {
                out.push(task.await.unwrap());
            }
            out
        };
        let first = fetch_all(server_app.clone(), uris.clone()).await;
        let second = fetch_all(server_app.clone(), uris.clone()).await;
        assert_eq!(first, second, "the cache returned a different image");
        for (i, a) in first.iter().enumerate() {
            for (j, b) in first.iter().enumerate() {
                assert!(
                    i == j || a != b,
                    "{} and {} returned one image",
                    uris[i],
                    uris[j]
                );
            }
        }

        // 6. Stop fake server and check that a NEW router over the same folders
        // still lists decks, validates them and serves cached images with no network!
        drop(fake_server);

        let offline_opts = ServerOptions {
            web_dir: temp_web.path().to_path_buf(),
            cache_dir: temp_cache.path().to_path_buf(),
            data_dir: temp_data.path().to_path_buf(),
            scryfall_api_base: Some("http://127.0.0.1:9".to_string()), // closed port
            ..Default::default()
        };
        let offline_app = app_with_options(offline_opts);

        // Decks list works offline
        let req = Request::builder()
            .uri("/api/decks")
            .body(Body::empty())
            .unwrap();
        let res = offline_app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // Validate works offline
        let req = Request::builder()
            .method("POST")
            .uri("/api/decks/validate")
            .header("Content-Type", "application/json")
            .body(Body::from(validate_body.to_string()))
            .unwrap();
        let res = offline_app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);

        // Image serves offline from local disk cache
        let req = Request::builder()
            .uri("/api/images/11111111-1111-1111-1111-111111111111/0/grid")
            .body(Body::empty())
            .unwrap();
        let res = offline_app.clone().oneshot(req).await.unwrap();
        assert_eq!(res.status(), StatusCode::OK);
    }
}
