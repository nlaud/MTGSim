//! The fake Scryfall HTTP server: routes, handlers and the test server handle.

use crate::*;
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use tokio::net::TcpListener;
use tokio::sync::oneshot;

#[derive(Clone)]
pub struct AppState {
    pub inner: Arc<Mutex<ServerState>>,
}

pub struct ServerState {
    pub base_url: String,
    pub updated_at: String,
    pub bulk_downloads_count: usize,
    pub image_downloads_count: usize,
    pub named_lookups_count: usize,
    /// Each bulk file request, with the byte it starts at.
    pub bulk_requests: Vec<(String, usize)>,
    /// A planned stall for the next requests of one bulk file.
    pub stall: Option<BulkStall>,
}

/// Makes the next `times` requests of `file` send `after_bytes` bytes and then stall.
#[derive(Debug, Clone)]
pub struct BulkStall {
    pub file: String,
    pub after_bytes: usize,
    pub times: u32,
}

#[derive(Debug, Deserialize)]
pub struct NamedQuery {
    pub exact: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct BumpRequest {
    pub updated_at: String,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/bulk-data", get(handle_bulk_data))
        .route("/bulk/{file}", get(handle_bulk_file))
        .route("/cards/named", get(handle_card_named))
        .route("/cards/{set}/{number}", get(handle_card_set_number))
        .route("/images/{id}/{face}/{size}", get(handle_card_image))
        .route("/admin/bump-updated-at", post(handle_bump_updated_at))
        .with_state(state)
}

async fn handle_bulk_data(State(state): State<AppState>) -> impl IntoResponse {
    let (base_url, updated_at) = {
        let guard = state.inner.lock().expect("lock state");
        (guard.base_url.clone(), guard.updated_at.clone())
    };

    let body = serde_json::json!({
        "object": "list",
        "has_more": false,
        "data": [
            {
                "object": "bulk_data",
                "id": "bulk-oracle-id",
                "type": "oracle_cards",
                "updated_at": updated_at,
                "name": "Oracle Cards",
                "description": "One object per Oracle ID.",
                "uri": format!("{base_url}/bulk-data/bulk-oracle-id"),
                "jsonl_download_uri": format!("{base_url}/bulk/oracle_cards.jsonl.gz"),
                "compressed_size": 1024
            },
            {
                "object": "bulk_data",
                "id": "bulk-default-id",
                "type": "default_cards",
                "updated_at": updated_at,
                "name": "Default Cards",
                "description": "Every card on Scryfall.",
                "uri": format!("{base_url}/bulk-data/bulk-default-id"),
                "jsonl_download_uri": format!("{base_url}/bulk/default_cards.jsonl.gz"),
                "compressed_size": 2048
            },
            {
                "object": "bulk_data",
                "id": "bulk-rulings-id",
                "type": "rulings",
                "updated_at": updated_at,
                "name": "Rulings",
                "description": "Official rulings.",
                "uri": format!("{base_url}/bulk-data/bulk-rulings-id"),
                "jsonl_download_uri": format!("{base_url}/bulk/rulings.jsonl.gz"),
                "compressed_size": 512
            }
        ]
    });

    (
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
}

async fn handle_bulk_file(
    State(state): State<AppState>,
    AxumPath(file): AxumPath<String>,
    headers: HeaderMap,
) -> Response {
    // "Range: bytes=N-" asks for the file from byte N, the way a resumed download does.
    let range_start = headers
        .get(header::RANGE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("bytes="))
        .and_then(|v| v.strip_suffix('-'))
        .and_then(|v| v.parse::<usize>().ok());

    let (base_url, stall_after) = {
        let mut guard = state.inner.lock().expect("lock state");
        guard.bulk_downloads_count += 1;
        guard
            .bulk_requests
            .push((file.clone(), range_start.unwrap_or(0)));
        let stall_after = match guard.stall.as_mut() {
            Some(stall) if stall.file == file && stall.times > 0 => {
                stall.times -= 1;
                Some(stall.after_bytes)
            }
            _ => None,
        };
        (guard.base_url.clone(), stall_after)
    };

    let all_cards = build_synthetic_cards(&base_url);
    let bytes = match file.as_str() {
        "oracle_cards.jsonl.gz" => {
            // Distinct cards by oracle_id. Like the real file, it includes token cards.
            let mut seen = std::collections::HashSet::new();
            let mut list = Vec::new();
            for c in all_cards {
                let oid = c.get("oracle_id").and_then(|v| v.as_str()).unwrap_or("");
                if seen.insert(oid.to_string()) {
                    list.push(c);
                }
            }
            build_gzipped_jsonl(&list)
        }
        "default_cards.jsonl.gz" => build_gzipped_jsonl(&all_cards),
        "rulings.jsonl.gz" => build_gzipped_jsonl(&build_rulings()),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };

    let total = bytes.len();
    let start = range_start.unwrap_or(0).min(total);
    let rest = Bytes::from(bytes).slice(start..);
    let mut response_headers = vec![
        (header::CONTENT_TYPE, "application/gzip".to_string()),
        (header::ACCEPT_RANGES, "bytes".to_string()),
        (header::CONTENT_LENGTH, rest.len().to_string()),
    ];
    let status = if range_start.is_some() {
        response_headers.push((
            header::CONTENT_RANGE,
            format!("bytes {start}-{}/{total}", total.saturating_sub(1)),
        ));
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    };

    let body = match stall_after {
        // Send the first bytes, then keep the connection open with no more data.
        Some(after) => Body::from_stream(StallingBody {
            head: Some(rest.slice(..after.min(rest.len()))),
        }),
        None => Body::from(rest),
    };

    let mut response = Response::new(body);
    *response.status_mut() = status;
    for (name, value) in response_headers {
        if let Ok(value) = value.parse() {
            response.headers_mut().insert(name, value);
        }
    }
    response
}

/// A response body that sends its head and then never sends anything again, like a connection
/// that stalls.
struct StallingBody {
    head: Option<Bytes>,
}

impl futures_core::Stream for StallingBody {
    type Item = Result<Bytes, std::convert::Infallible>;

    fn poll_next(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        match self.head.take() {
            Some(head) => Poll::Ready(Some(Ok(head))),
            // Never ready, and no wake-up: the client sees a silent connection.
            None => Poll::Pending,
        }
    }
}

async fn handle_card_named(
    State(state): State<AppState>,
    Query(query): Query<NamedQuery>,
) -> Response {
    let base_url = {
        let mut guard = state.inner.lock().expect("lock state");
        guard.named_lookups_count += 1;
        guard.base_url.clone()
    };

    let exact = match query.exact {
        Some(name) => name,
        None => {
            return (
                StatusCode::BAD_REQUEST,
                [(header::CONTENT_TYPE, "application/json")],
                serde_json::json!({"object":"error","code":"bad_request","status":400,"details":"Missing exact parameter."}).to_string(),
            ).into_response();
        }
    };

    let mut all_cards = build_synthetic_cards(&base_url);
    all_cards.push(build_secret_single(&base_url));

    for card in all_cards {
        let name = card.get("name").and_then(|v| v.as_str()).unwrap_or("");
        if name.eq_ignore_ascii_case(&exact) {
            return (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json")],
                card.to_string(),
            )
                .into_response();
        }
    }

    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "application/json")],
        serde_json::json!({
            "object": "error",
            "code": "not_found",
            "status": 404,
            "details": format!("No cards found matching exact name '{exact}'.")
        })
        .to_string(),
    )
        .into_response()
}

async fn handle_card_set_number(
    State(state): State<AppState>,
    AxumPath((set, number)): AxumPath<(String, String)>,
) -> Response {
    let base_url = {
        let guard = state.inner.lock().expect("lock state");
        guard.base_url.clone()
    };

    let mut all_cards = build_synthetic_cards(&base_url);
    all_cards.push(build_secret_single(&base_url));

    for card in all_cards {
        let c_set = card.get("set").and_then(|v| v.as_str()).unwrap_or("");
        let c_num = card
            .get("collector_number")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if c_set.eq_ignore_ascii_case(&set) && c_num.eq_ignore_ascii_case(&number) {
            return (
                StatusCode::OK,
                [(header::CONTENT_TYPE, "application/json")],
                card.to_string(),
            )
                .into_response();
        }
    }

    (
        StatusCode::NOT_FOUND,
        [(header::CONTENT_TYPE, "application/json")],
        serde_json::json!({
            "object": "error",
            "code": "not_found",
            "status": 404,
            "details": format!("Card not found: {set}/{number}")
        })
        .to_string(),
    )
        .into_response()
}

async fn handle_card_image(
    State(state): State<AppState>,
    AxumPath((id, face, size_str)): AxumPath<(String, String, String)>,
) -> Response {
    {
        let mut guard = state.inner.lock().expect("lock state");
        guard.image_downloads_count += 1;
    }

    let (w, h) = if size_str.starts_with("art") {
        (626, 457)
    } else if size_str.starts_with("display") || size_str.starts_with("large") {
        (672, 936)
    } else {
        (488, 680)
    };

    let seed = id.bytes().chain(face.bytes()).fold(17u32, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(u32::from(b))
    });
    let png_bytes = create_card_png(w, h, seed);
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        png_bytes,
    )
        .into_response()
}

async fn handle_bump_updated_at(
    State(state): State<AppState>,
    axum::Json(payload): axum::Json<BumpRequest>,
) -> StatusCode {
    let mut guard = state.inner.lock().expect("lock state");
    guard.updated_at = payload.updated_at;
    StatusCode::OK
}

pub struct FakeScryfallServer {
    addr: SocketAddr,
    shutdown: Option<oneshot::Sender<()>>,
    pub state: Arc<Mutex<ServerState>>,
}

impl FakeScryfallServer {
    pub async fn start(port: u16) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let listener = TcpListener::bind(format!("127.0.0.1:{port}")).await?;
        let addr = listener.local_addr()?;
        let base_url = format!("http://127.0.0.1:{}", addr.port());

        let state = Arc::new(Mutex::new(ServerState {
            base_url,
            updated_at: DEFAULT_UPDATED_AT.to_string(),
            bulk_downloads_count: 0,
            image_downloads_count: 0,
            named_lookups_count: 0,
            bulk_requests: Vec::new(),
            stall: None,
        }));

        let app_state = AppState {
            inner: Arc::clone(&state),
        };
        let app = router(app_state);

        let (tx, rx) = oneshot::channel();
        tokio::spawn(async move {
            axum::serve(listener, app)
                .with_graceful_shutdown(async {
                    let _ = rx.await;
                })
                .await
                .ok();
        });

        Ok(Self {
            addr,
            shutdown: Some(tx),
            state,
        })
    }

    pub fn base_url(&self) -> String {
        format!("http://127.0.0.1:{}", self.addr.port())
    }

    pub fn addr(&self) -> SocketAddr {
        self.addr
    }

    /// Makes the next `times` requests of the bulk file `file` stall after `after_bytes` bytes.
    pub fn stall_bulk_file(&self, file: &str, after_bytes: usize, times: u32) {
        let mut guard = self.state.lock().expect("lock state");
        guard.stall = Some(BulkStall {
            file: file.to_string(),
            after_bytes,
            times,
        });
    }

    /// Each bulk file request so far, with the byte it started at.
    pub fn bulk_requests(&self) -> Vec<(String, usize)> {
        self.state.lock().expect("lock state").bulk_requests.clone()
    }

    pub fn set_updated_at(&self, new_ts: &str) {
        let mut guard = self.state.lock().expect("lock state");
        guard.updated_at = new_ts.to_string();
    }

    pub fn stop(&mut self) {
        if let Some(tx) = self.shutdown.take() {
            let _ = tx.send(());
        }
    }
}

impl Drop for FakeScryfallServer {
    fn drop(&mut self) {
        self.stop();
    }
}
