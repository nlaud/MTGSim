//! An outside client plays seats against bot seats that the server plays itself.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use fake_scryfall::FakeScryfallServer;
use futures_util::{SinkExt, StreamExt};
use http_body_util::BodyExt;
use mtg_core::DecisionRequest;
use mtg_core::rng::Rng;
use mtg_server::{ServerOptions, app_with_options};
use mtg_sim::stdio_bot::{WireBot, wire_decision};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;
use tower::ServiceExt;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(v) => {
            builder = builder.header("Content-Type", "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let res = app
        .clone()
        .oneshot(builder.body(body).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

struct Server {
    app: axum::Router,
    addr: std::net::SocketAddr,
    _dirs: Vec<tempfile::TempDir>,
    _fake: FakeScryfallServer,
}

async fn start() -> Server {
    let fake = FakeScryfallServer::start(0).await.expect("fake server");
    let web = tempfile::tempdir().unwrap();
    std::fs::write(web.path().join("index.html"), "<html></html>").unwrap();
    let cache = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let app = app_with_options(ServerOptions {
        web_dir: web.path().to_path_buf(),
        cache_dir: cache.path().to_path_buf(),
        data_dir: data.path().to_path_buf(),
        scryfall_api_base: Some(fake.base_url()),
        ..Default::default()
    });
    let (status, _) = call(&app, "POST", "/api/cards/update", None).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let mut ready = false;
    for _ in 0..1200 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (_, status) = call(&app, "GET", "/api/cards/status", None).await;
        if status["state"] == "ready" {
            ready = true;
            break;
        }
    }
    assert!(ready, "card data never became ready");
    let (status, _) = call(
        &app,
        "POST",
        "/api/decks",
        Some(json!({
            "name": "Green Deck",
            "format": "modern",
            "text": "20 Synthetic Forest\n20 Synthetic Trampler",
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let served = app.clone();
    tokio::spawn(async move {
        axum::serve(listener, served).await.unwrap();
    });
    Server {
        app,
        addr,
        _dirs: vec![web, cache, data],
        _fake: fake,
    }
}

async fn next_message(socket: &mut Socket) -> Value {
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(30), socket.next())
            .await
            .expect("timed out waiting for a message")
            .expect("socket closed")
            .expect("socket error");
        if let Message::Text(text) = msg {
            return serde_json::from_str(text.as_str()).unwrap();
        }
    }
}

/// Plays seat 0 with the stdio policy until `gameOver`, and returns that message.
async fn play_seat_zero(server: &Server, game_id: &str, player_count: u64) -> Value {
    let url = format!("ws://{}/api/games/{game_id}/ws?view=0", server.addr);
    let (mut socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let hello = next_message(&mut socket).await;
    assert_eq!(hello["type"], "hello");
    assert_eq!(hello["seat"], 0);
    assert_eq!(hello["playerCount"], player_count);

    let mut rng = Rng::seed_from_u64(3);
    let mut answered = 0;
    loop {
        let message = next_message(&mut socket).await;
        match message["type"].as_str().unwrap() {
            "seatView" => {
                let request = &message["decisionRequest"];
                if request.is_null() {
                    continue;
                }
                let request: DecisionRequest = serde_json::from_value(request.clone()).unwrap();
                if request.seat() != Some(0) {
                    continue;
                }
                answered += 1;
                assert!(answered < 20_000, "the game never ended");
                let decision = wire_decision(&request, WireBot::Heuristic, &mut rng);
                let reply = json!({"type": "decision", "decision": decision});
                socket
                    .send(Message::Text(reply.to_string().into()))
                    .await
                    .unwrap();
            }
            "gameOver" => return message,
            "error" => panic!("server refused a decision: {}", message["message"]),
            other => panic!("unexpected message {other}"),
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_websocket_client_plays_against_a_heuristic_bot_to_game_over() {
    let server = start().await;
    let (status, created) = call(
        &server.app,
        "POST",
        "/api/games",
        Some(json!({
            "deckSlugs": ["green-deck", "green-deck"],
            "seed": 21,
            "bots": [null, "heuristic"],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let game_id = created["gameId"].as_str().unwrap().to_string();
    let over = play_seat_zero(&server, &game_id, 2).await;
    let placements = over["placements"].as_array().unwrap();
    assert_eq!(placements.len(), 2);
    assert!(placements.iter().any(|p| p == 1));
    assert!(!over["reason"].as_str().unwrap().is_empty());

    // The bot seat belongs to the server.
    let url = format!("ws://{}/api/games/{game_id}/ws?view=1", server.addr);
    let (mut socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let _hello = next_message(&mut socket).await;
    let reply = json!({"type": "decision", "decision": {"action": "keep"}});
    socket
        .send(Message::Text(reply.to_string().into()))
        .await
        .unwrap();
    let mut refused = false;
    for _ in 0..3 {
        if next_message(&mut socket).await["type"] == "error" {
            refused = true;
            break;
        }
    }
    assert!(refused, "a decision for a bot seat must be refused");
}

#[tokio::test(flavor = "multi_thread")]
async fn three_seats_with_two_bots_play_to_game_over() {
    let server = start().await;
    let (status, created) = call(
        &server.app,
        "POST",
        "/api/games",
        Some(json!({
            "deckSlugs": ["green-deck", "green-deck", "green-deck"],
            "seed": 8,
            "bots": [null, "heuristic", "random"],
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let game_id = created["gameId"].as_str().unwrap().to_string();
    let over = play_seat_zero(&server, &game_id, 3).await;
    // Seats that left at different times place by the order they left: one winner, then second
    // and third place, not a shared second place.
    let mut placements: Vec<u64> = over["placements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_u64().unwrap())
        .collect();
    placements.sort_unstable();
    assert_eq!(placements, vec![1, 2, 3], "{over}");
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_bot_requests_are_refused() {
    let server = start().await;
    let decks = json!(["green-deck", "green-deck"]);
    let (status, body) = call(
        &server.app,
        "POST",
        "/api/games",
        Some(json!({"deckSlugs": decks, "bots": [null, "no-such-bot"]})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].to_string().contains("no-such-bot"), "{body}");
    let (status, _) = call(
        &server.app,
        "POST",
        "/api/games",
        Some(json!({"deckSlugs": decks, "bots": ["heuristic"]})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
