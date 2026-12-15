use axum::body::Body;
use axum::http::{Request, StatusCode};
use fake_scryfall::FakeScryfallServer;
use futures_util::{SinkExt, StreamExt};
use http_body_util::BodyExt;
use mtg_server::{ServerOptions, app_with_options};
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
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, json)
}

async fn next_message(socket: &mut Socket) -> (String, Value) {
    loop {
        let msg = tokio::time::timeout(Duration::from_secs(10), socket.next())
            .await
            .expect("timed out waiting for a message")
            .expect("socket closed")
            .expect("socket error");
        if let Message::Text(text) = msg {
            let text = text.to_string();
            let value = serde_json::from_str(&text).unwrap();
            return (text, value);
        }
    }
}

async fn send(socket: &mut Socket, decision: Value) {
    let message = json!({"type": "decision", "decision": decision});
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

async fn send_answering(socket: &mut Socket, decision: Value, index: &Value) {
    let message = json!({"type": "decision", "decision": decision, "answers": index});
    socket
        .send(Message::Text(message.to_string().into()))
        .await
        .unwrap();
}

fn choose(request: &Value) -> Value {
    match request["kind"].as_str().unwrap() {
        "mulligan" => json!({"action": "keep"}),
        "londonMulliganBottom" => {
            let count = request["count"].as_u64().unwrap() as usize;
            let first = request["cards"][0].clone();
            json!({"action": "londonMulliganBottom", "cardIds": vec![first; count]})
        }
        "priority" => {
            let actions = request["actions"].as_array().unwrap();
            if let Some(action) = actions.iter().find(|a| a["kind"] == "playLand") {
                json!({"action": "playLand", "groupId": action["groupId"]})
            } else {
                json!({"action": "passPriority"})
            }
        }
        "discardToHandSize" => {
            let count = request["count"].as_u64().unwrap() as usize;
            let first = request["cards"][0].clone();
            json!({"action": "discard", "cardIds": vec![first; count]})
        }
        "declareAttackers" => json!({"action": "declareAttackers", "attacks": []}),
        "declareBlockers" => json!({"action": "declareBlockers", "blocks": []}),
        "payMana" => json!({"action": "payMana", "auto": true}),
        other => panic!("unexpected request {other}"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn two_seats_and_a_full_view_play_through_two_turns() {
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
    for (name, text) in [
        ("Plains Deck", "40 Synthetic Plains"),
        ("Bear Deck", "40 Synthetic Bear"),
    ] {
        let (status, _) = call(
            &app,
            "POST",
            "/api/decks",
            Some(json!({"name": name, "format": "modern", "text": text})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
    }

    let (status, _) = call(
        &app,
        "POST",
        "/api/games",
        Some(json!({"deckSlugs": ["plains-deck", "no-such-deck"], "seed": 5})),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, created) = call(
        &app,
        "POST",
        "/api/games",
        Some(json!({"deckSlugs": ["plains-deck", "bear-deck"], "seed": 11})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let game_id = created["gameId"].as_str().unwrap().to_string();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let served = app.clone();
    let server = tokio::spawn(async move {
        axum::serve(listener, served).await.unwrap();
    });

    let connect = |view: &str| {
        let url = format!("ws://{addr}/api/games/{game_id}/ws?view={view}");
        async move { tokio_tungstenite::connect_async(url).await.unwrap().0 }
    };
    let mut seat0 = connect("0").await;
    let mut seat1 = connect("1").await;
    let mut full = connect("full").await;

    assert!(
        tokio_tungstenite::connect_async(format!("ws://{addr}/api/games/{game_id}/ws?view=7"))
            .await
            .is_err()
    );

    for (socket, seat) in [
        (&mut seat0, json!(0)),
        (&mut seat1, json!(1)),
        (&mut full, Value::Null),
    ] {
        let (_, hello) = next_message(socket).await;
        assert_eq!(hello["type"], "hello");
        assert_eq!(hello["protocolVersion"], 1);
        assert_eq!(hello["seat"], seat);
        assert_eq!(hello["playerCount"], 2);
    }

    let (_, first_full) = next_message(&mut full).await;
    let (_, first0) = next_message(&mut seat0).await;
    let (_, _first1) = next_message(&mut seat1).await;
    assert_eq!(first_full["type"], "fullView");
    assert_eq!(first0["type"], "seatView");

    let plains_id = first_full["view"]["players"][0]["hand"][0]["state"]["kind"]["value"]
        .as_str()
        .unwrap()
        .to_string();
    let bear_id = first_full["view"]["players"][1]["hand"][0]["state"]["kind"]["value"]
        .as_str()
        .unwrap()
        .to_string();
    assert_ne!(plains_id, bear_id);

    let mut latest_full = first_full;
    let mut seen_request = false;
    let mut decisions = 0;
    while latest_full["view"]["turnNumber"].as_u64().unwrap() < 3 {
        let request = latest_full["decisionRequest"].clone();
        assert!(
            !request.is_null(),
            "full view must carry the pending request"
        );
        let seat = request["seat"].as_u64().unwrap() as usize;
        let decision = choose(&request);

        if decisions == 0 {
            let other = if seat == 0 { &mut seat1 } else { &mut seat0 };
            send(other, json!({"action": "keep"})).await;
            let (_, error) = next_message(other).await;
            assert_eq!(error["type"], "error");
        }

        let index = latest_full["view"]["decisionIndex"].clone();

        if decisions == 2 {
            send(
                &mut full,
                json!({"action": "setLife", "seat": 0, "life": "20"}),
            )
            .await;
            for socket in [&mut full, &mut seat0, &mut seat1] {
                let (_, view) = next_message(socket).await;
                assert_ne!(view["type"], "error");
            }
        }

        let acting = if seat == 0 { &mut seat0 } else { &mut seat1 };
        send_answering(acting, decision.clone(), &index).await;
        decisions += 1;

        let (_, new_full) = next_message(&mut full).await;
        let (text0, view0) = next_message(&mut seat0).await;
        let (text1, view1) = next_message(&mut seat1).await;
        assert_eq!(view0["type"], "seatView");
        assert_eq!(view1["type"], "seatView");

        let hidden_text = |mut view: Value| {
            for player in view["view"]["players"].as_array_mut().unwrap() {
                player["graveyard"] = Value::Null;
            }
            view["view"]["battlefield"] = Value::Null;
            view.to_string()
        };
        assert!(
            !hidden_text(view0.clone()).contains(&bear_id),
            "seat 0 saw seat 1's card id"
        );
        assert!(
            !hidden_text(view1.clone()).contains(&plains_id),
            "seat 1 saw seat 0's card id"
        );
        assert!(view0["view"]["players"][1]["hand"].is_null());
        assert!(view1["view"]["players"][0]["hand"].is_null());
        assert!(!text0.is_empty() && !text1.is_empty());
        for (idx, view) in [(0u64, &view0), (1u64, &view1)] {
            let req = &view["decisionRequest"];
            if !req.is_null() && req["kind"] != "gameOver" {
                assert_eq!(req["seat"].as_u64().unwrap(), idx);
                seen_request = true;
            }
        }
        latest_full = new_full;
        assert!(decisions < 500, "game did not progress");

        if decisions == 1 {
            let again = if seat == 0 { &mut seat0 } else { &mut seat1 };
            send_answering(again, decision, &index).await;
        }
    }
    assert!(seen_request);

    let (status, replay_file) =
        call(&app, "GET", &format!("/api/games/{game_id}/replay"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(replay_file["formatVersion"], 1);
    let (status, replayed) = call(
        &app,
        "POST",
        "/api/games/replay",
        Some(json!({"replay": replay_file, "upto": null})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let replay_id = replayed["gameId"].as_str().unwrap();
    let mut replay_full =
        tokio_tungstenite::connect_async(format!("ws://{addr}/api/games/{replay_id}/ws?view=full"))
            .await
            .unwrap()
            .0;
    let (_, replay_hello) = next_message(&mut replay_full).await;
    assert_eq!(replay_hello["type"], "hello");
    let (_, replay_first) = next_message(&mut replay_full).await;
    assert_eq!(
        serde_json::to_string(&replay_first["view"]).unwrap(),
        serde_json::to_string(&latest_full["view"]).unwrap()
    );

    let (status, rewound) = call(
        &app,
        "POST",
        "/api/games/replay",
        Some(json!({"replay": replay_file, "upto": 2})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_ne!(rewound["gameId"], replayed["gameId"]);

    server.abort();
}

#[tokio::test]
async fn token_art_comes_from_the_card_that_makes_the_token() {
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

    let beast = |source: Value, power: i32| {
        json!({
            "name": "Beast token",
            "cardTypes": ["creature"],
            "supertypes": [],
            "subtypes": ["Beast"],
            "colors": ["green"],
            "power": power,
            "toughness": 4,
            "keywords": [],
            "source": source,
        })
    };
    let (status, found) = call(
        &app,
        "POST",
        "/api/tokens/art",
        Some(beast(json!("00000000-0000-0000-0000-000000000020"), 4)),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["printingId"], "25252525-2525-2525-2525-252525252525");

    let (_, found) = call(&app, "POST", "/api/tokens/art", Some(beast(Value::Null, 4))).await;
    assert_eq!(found["printingId"], "25252525-2525-2525-2525-252525252525");
    let (_, found) = call(&app, "POST", "/api/tokens/art", Some(beast(Value::Null, 9))).await;
    assert_eq!(found["printingId"], Value::Null);
}

#[tokio::test(flavor = "multi_thread")]
async fn controlling_another_player_routes_requests_and_blocks_controlled_seat() {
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
    for _ in 0..1200 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let (_, status) = call(&app, "GET", "/api/cards/status", None).await;
        if status["state"] == "ready" {
            break;
        }
    }
    for (name, text) in [
        ("Reins Deck", "40 Synthetic Reins"),
        (
            "Controlled Deck",
            "20 Synthetic Forest\n20 Synthetic Squire",
        ),
    ] {
        let (status, _) = call(
            &app,
            "POST",
            "/api/decks",
            Some(json!({"name": name, "format": "freeform", "text": text})),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
    }

    let (status, created) = call(
        &app,
        "POST",
        "/api/games",
        Some(json!({"deckSlugs": ["reins-deck", "controlled-deck"], "seed": 7})),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let game_id = created["gameId"].as_str().unwrap().to_string();

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let served = app.clone();
    let server = tokio::spawn(async move {
        axum::serve(listener, served).await.unwrap();
    });

    let connect = |view: &str| {
        let url = format!("ws://{addr}/api/games/{game_id}/ws?view={view}");
        async move { tokio_tungstenite::connect_async(url).await.unwrap().0 }
    };
    let mut seat0 = connect("0").await;
    let mut seat1 = connect("1").await;
    let mut full = connect("full").await;

    for socket in [&mut seat0, &mut seat1, &mut full] {
        let _ = next_message(socket).await;
    }
    let (_, mut latest_full) = next_message(&mut full).await;
    let (_, mut latest0) = next_message(&mut seat0).await;
    let (_, mut latest1) = next_message(&mut seat1).await;

    let mut cast_reins = false;
    let mut acted_for_seat1 = false;
    for _ in 0..200 {
        let active = latest_full["view"]["activePlayer"].as_u64().unwrap();
        let step = latest_full["view"]["step"].as_str().unwrap();
        let req = latest_full["decisionRequest"].clone();
        let index = latest_full["view"]["decisionIndex"].clone();

        if latest_full["view"]["players"][1]["controlledBy"] == json!(0)
            && active == 1
            && step == "preCombatMain"
            && !acted_for_seat1
        {
            assert!(
                !latest0["view"]["players"][1]["hand"].is_null(),
                "controlling seat must see controlled seat's hand"
            );
            assert!(
                latest1["decisionRequest"].is_null(),
                "controlled seat must not receive decision requests"
            );
            assert_eq!(latest0["decisionRequest"]["seat"], json!(1));

            send_answering(&mut seat1, json!({"action": "passPriority"}), &index).await;
            let (_, err) = next_message(&mut seat1).await;
            assert_eq!(err["type"], "error");
            assert_eq!(err["message"], "It is not your turn to decide");

            let actions = latest0["decisionRequest"]["actions"].as_array().unwrap();
            let play_land = actions
                .iter()
                .find(|a| a["kind"] == "playLand")
                .expect("controlled seat can play a land");
            send_answering(
                &mut seat0,
                json!({"action": "playLand", "groupId": play_land["groupId"]}),
                &index,
            )
            .await;
            acted_for_seat1 = true;
        } else {
            let ask_seat = req["seat"].as_u64().unwrap() as usize;
            let controlled_by = latest_full["view"]["players"][ask_seat]["controlledBy"]
                .as_u64()
                .map(|s| s as usize);
            let decider = controlled_by.unwrap_or(ask_seat);
            let decision = match req["kind"].as_str().unwrap() {
                "mulligan" => json!({"action": "keep"}),
                "priority"
                    if !cast_reins && active == 0 && ask_seat == 0 && step == "preCombatMain" =>
                {
                    let cast = req["actions"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|a| a["kind"] == "castSpell")
                        .unwrap();
                    cast_reins = true;
                    json!({"action": "castSpell", "groupId": cast["groupId"]})
                }
                "chooseTargets" => json!({
                    "action": "chooseTargets",
                    "targets": [{"kind": "player", "value": 1}]
                }),
                _ => json!({"action": "passPriority"}),
            };
            let acting = if decider == 0 { &mut seat0 } else { &mut seat1 };
            send_answering(acting, decision, &index).await;
        }

        latest_full = next_message(&mut full).await.1;
        latest0 = next_message(&mut seat0).await.1;
        latest1 = next_message(&mut seat1).await.1;
        if acted_for_seat1 && latest_full["view"]["battlefield"].as_array().unwrap().len() == 1 {
            break;
        }
    }

    assert!(cast_reins);
    assert!(
        acted_for_seat1,
        "never reached Seat 1's controlled Main 1 and played a land"
    );
    let land = &latest_full["view"]["battlefield"][0];
    assert_eq!(land["state"]["controller"], json!(1));
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn attraction_lights_reach_game_from_default_and_named_printings() {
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
        tokio::time::sleep(Duration::from_millis(50)).await;
        let (_, s) = call(&app, "GET", "/api/cards/status", None).await;
        if s["state"] == "ready" {
            ready = true;
            break;
        }
    }
    assert!(ready, "card data never became ready");

    let (status, deck_res) = call(
        &app,
        "POST",
        "/api/decks",
        Some(json!({
            "name": "Attraction Printings",
            "format": "freeform",
            "text": "1 Synthetic Carousel\n1 Synthetic Carousel (SYN) 612b\n40 Synthetic Plains"
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{deck_res}");
    let slug = deck_res["slug"].as_str().unwrap().to_string();

    let (status, game_res) = call(
        &app,
        "POST",
        "/api/games",
        Some(json!({
            "deckSlugs": [slug, slug],
            "seed": 42
        })),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{game_res}");
    let game_id = game_res["gameId"].as_str().unwrap();

    let (status, replay_res) =
        call(&app, "GET", &format!("/api/games/{game_id}/replay"), None).await;
    assert_eq!(status, StatusCode::OK);
    let lights = replay_res["attractionLights"][0].as_array().unwrap();
    assert_eq!(lights.len(), 2);
    assert_eq!(lights[0][1], json!([2, 6]));
    assert_eq!(lights[1][1], json!([1, 4]));
}
