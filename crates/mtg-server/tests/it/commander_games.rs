use axum::body::Body;
use axum::http::{Request, StatusCode};
use fake_scryfall::FakeScryfallServer;
use futures_util::StreamExt;
use http_body_util::BodyExt;
use mtg_server::{ServerOptions, app_with_options};
use serde_json::{Value, json};
use std::time::Duration;
use tokio_tungstenite::tungstenite::Message;
use tower::ServiceExt;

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
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

struct Setup {
    app: axum::Router,
    _fake: FakeScryfallServer,
    _dirs: Vec<tempfile::TempDir>,
}

async fn setup() -> Setup {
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
    Setup {
        app,
        _fake: fake,
        _dirs: vec![web, cache, data],
    }
}

async fn save_deck(app: &axum::Router, name: &str, format: &str, text: &str) -> String {
    let (status, body) = call(
        app,
        "POST",
        "/api/decks",
        Some(json!({"name": name, "format": format, "text": text})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["slug"].as_str().unwrap().to_string()
}

#[tokio::test(flavor = "multi_thread")]
async fn formats_list_has_the_player_ranges_and_deck_rules() {
    let setup = setup().await;
    let (status, body) = call(&setup.app, "GET", "/api/formats", None).await;
    assert_eq!(status, StatusCode::OK);
    let formats = body.as_array().unwrap();
    let find = |key: &str| formats.iter().find(|f| f["key"] == key).unwrap();
    let commander = find("commander");
    assert_eq!(commander["displayName"], "Commander");
    assert_eq!(commander["startingLife"], 40);
    assert_eq!(commander["minPlayers"], 2);
    assert_eq!(commander["maxPlayers"], 6);
    assert_eq!(commander["deck"]["minSize"], 100);
    assert_eq!(find("brawl")["deck"]["minSize"], 60);
    assert_eq!(find("standard")["startingLife"], 20);
    assert_eq!(formats.len(), 9);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_commander_game_gives_every_seat_its_commanders_and_forty_life() {
    let setup = setup().await;
    let texts = fake_scryfall::four_invented_commander_decks();
    let mut slugs = Vec::new();
    for (i, text) in texts.iter().take(3).enumerate() {
        slugs.push(save_deck(&setup.app, &format!("Pod {i}"), "commander", text).await);
    }
    slugs.push(slugs[0].clone());

    let (status, body) = call(
        &setup.app,
        "POST",
        "/api/games",
        Some(json!({"deckSlugs": slugs, "seed": 5})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["format"], "commander");
    let game_id = body["gameId"].as_str().unwrap().to_string();

    let (status, replay) = call(
        &setup.app,
        "GET",
        &format!("/api/games/{game_id}/replay"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(replay["config"]["startingLife"], "40");
    assert_eq!(replay["config"]["playerCount"], 4);
    let commanders = replay["commanders"].as_array().unwrap();
    assert_eq!(commanders.len(), 4);
    assert_eq!(commanders[0].as_array().unwrap().len(), 1);
    assert_eq!(commanders[1].as_array().unwrap().len(), 2);
    assert_eq!(replay["decks"][0].as_array().unwrap().len(), 99);

    let start = |replay: &Value| json!({"replay": replay, "upto": null});
    let (status, body) = call(&setup.app, "POST", "/api/replays", Some(replay.clone())).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let mut other_data = replay.clone();
    other_data["commanders"][1][0] = json!("no-such-card");
    for (uri, body) in [
        ("/api/replays", other_data.clone()),
        ("/api/games/replay", start(&other_data)),
    ] {
        let (status, body) = call(&setup.app, "POST", uri, Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{uri}");
        let message = body["error"].as_str().unwrap_or_default();
        assert!(message.contains("no-such-card"), "{uri}: {message}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_replay_seat_view_says_nothing_about_the_hands_of_other_players() {
    let setup = setup().await;
    let cycling = save_deck(
        &setup.app,
        "Cycling",
        "freeform",
        "20 Synthetic Drifter\n40 Synthetic Forest",
    )
    .await;
    let (status, body) = call(
        &setup.app,
        "POST",
        "/api/games",
        Some(json!({"deckSlugs": [cycling, cycling], "seed": 6})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let game_id = body["gameId"].as_str().unwrap();
    let uri = format!("/api/games/{game_id}/replay");
    let (_, replay) = call(&setup.app, "GET", &uri, None).await;
    let (status, body) = call(&setup.app, "POST", "/api/replays", Some(replay)).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let replay_id = body["replayId"].as_str().unwrap();
    let frame = async |view: &str| {
        let uri = format!("/api/replays/{replay_id}/frame?at=0&view={view}");
        call(&setup.app, "GET", &uri, None).await.1["view"].clone()
    };
    let hands = frame("full").await;
    let ids_in_hand = |seat: usize| -> Vec<Value> {
        let hand = hands["players"][seat]["hand"].as_array().unwrap();
        hand.iter().map(|card| card["id"].clone()).collect()
    };
    for seat in 0..2 {
        let view = frame(&seat.to_string()).await;
        let texts = view["abilityTexts"].as_array().unwrap();
        let about = |hand: Vec<Value>| texts.iter().any(|t| hand.contains(&t["groupId"]));
        assert!(about(ids_in_hand(seat)), "seat {seat} reads its own hand");
        assert!(!about(ids_in_hand(1 - seat)), "seat {seat} sees a hand");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_game_refuses_decks_of_another_format_and_names_them() {
    let setup = setup().await;
    let texts = fake_scryfall::four_invented_commander_decks();
    let commander = save_deck(&setup.app, "Cmd", "commander", &texts[0]).await;
    let modern = save_deck(&setup.app, "Mod", "modern", "40 Synthetic Plains").await;

    let (status, body) = call(
        &setup.app,
        "POST",
        "/api/games",
        Some(json!({"deckSlugs": [commander, modern], "format": "commander"})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let message = body["error"].as_str().unwrap_or_default().to_string();
    assert!(message.contains("'Mod' (Modern)"), "{message}");
    assert!(!message.contains(&modern), "{message}");
    assert!(!message.contains("'Cmd'"), "{message}");

    let (status, body) = call(
        &setup.app,
        "POST",
        "/api/games",
        Some(json!({"deckSlugs": [modern, commander]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["format"], "freeform");
    assert!(body["note"].as_str().unwrap().contains("Freeform"));

    let (status, body) = call(
        &setup.app,
        "POST",
        "/api/games",
        Some(json!({"deckSlugs": [modern, modern, modern]})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["format"], "modern");
    assert!(body["note"].is_null());

    let plain = save_deck(&setup.app, "Plain", "commander", "99 Synthetic Plains").await;
    let (status, body) = call(
        &setup.app,
        "POST",
        "/api/games",
        Some(json!({"deckSlugs": [commander, plain]})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("no commander"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_view_shows_the_commanders_in_the_command_zone() {
    let setup = setup().await;
    let texts = fake_scryfall::four_invented_commander_decks();
    let a = save_deck(&setup.app, "View A", "commander", &texts[0]).await;
    let b = save_deck(&setup.app, "View B", "commander", &texts[1]).await;
    let (status, body) = call(
        &setup.app,
        "POST",
        "/api/games",
        Some(json!({"deckSlugs": [a, b], "seed": 3})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let game_id = body["gameId"].as_str().unwrap();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = setup.app.clone();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let url = format!("ws://{addr}/api/games/{game_id}/ws?view=0");
    let (mut socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let mut view = Value::Null;
    for _ in 0..5 {
        let msg = tokio::time::timeout(Duration::from_secs(10), socket.next())
            .await
            .expect("message in time")
            .expect("socket open")
            .expect("no error");
        if let Message::Text(text) = msg {
            let value: Value = serde_json::from_str(&text).unwrap();
            if value["type"] == "seatView" {
                view = value["view"].clone();
                break;
            }
        }
    }
    assert!(view.is_object(), "no seat view arrived");
    let commanders = view["commanders"].as_array().unwrap();
    assert_eq!(commanders.len(), 3);
    assert_eq!(view["players"][0]["life"], "40");
    assert!(view["outsideGame"].is_array());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_seat_may_concede_out_of_turn_but_only_for_itself() {
    use futures_util::SinkExt;

    let setup = setup().await;
    let texts = fake_scryfall::four_invented_commander_decks();
    let a = save_deck(&setup.app, "Concede A", "commander", &texts[0]).await;
    let b = save_deck(&setup.app, "Concede B", "commander", &texts[1]).await;
    let (_, body) = call(
        &setup.app,
        "POST",
        "/api/games",
        Some(json!({"deckSlugs": [a, b], "seed": 3})),
    )
    .await;
    let game_id = body["gameId"].as_str().unwrap().to_string();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = setup.app.clone();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    let url = format!("ws://{addr}/api/games/{game_id}/ws?view=1");
    let (mut socket, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let send = |decision: Value| {
        Message::Text(
            json!({"type": "decision", "decision": decision})
                .to_string()
                .into(),
        )
    };

    socket
        .send(send(json!({"action": "concede", "seat": 0})))
        .await
        .unwrap();
    let mut refused = false;
    for _ in 0..6 {
        let msg = tokio::time::timeout(Duration::from_secs(10), socket.next())
            .await
            .expect("message in time")
            .expect("socket open")
            .expect("no error");
        if let Message::Text(text) = msg {
            let value: Value = serde_json::from_str(&text).unwrap();
            if value["type"] == "error" {
                assert!(
                    value["message"]
                        .as_str()
                        .unwrap()
                        .contains("only concede for itself")
                );
                refused = true;
                break;
            }
        }
    }
    assert!(refused, "conceding for another seat is refused");

    socket
        .send(send(json!({"action": "concede", "seat": 1})))
        .await
        .unwrap();
    let mut over = false;
    for _ in 0..8 {
        let msg = tokio::time::timeout(Duration::from_secs(10), socket.next())
            .await
            .expect("message in time")
            .expect("socket open")
            .expect("no error");
        if let Message::Text(text) = msg {
            let value: Value = serde_json::from_str(&text).unwrap();
            if value["type"] == "gameOver" {
                assert_eq!(value["placements"], json!([1, 2]));
                over = true;
                break;
            }
        }
    }
    assert!(over, "the game ends when the other seat concedes");
}
