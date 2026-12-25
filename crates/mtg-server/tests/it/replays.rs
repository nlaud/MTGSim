use axum::body::Body;
use axum::http::{Request, StatusCode};
use fake_scryfall::FakeScryfallServer;
use http_body_util::BodyExt;
use mtg_core::{
    CardDef, CardType, Decision, DecisionRequest, FormatConfig, Game, Qty, ReplayFile, Rng,
    SimpleCatalog, generate_legal_decision, replay,
};
use mtg_server::replays::{ReplayRegistry, ReplaySession};
use mtg_server::{ServerOptions, app_with_options};
use serde_json::Value;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tower::ServiceExt;

fn make_synthetic_catalog() -> Arc<SimpleCatalog> {
    let mut catalog = SimpleCatalog::new();
    catalog.add(CardDef::new(
        "synthetic-plains",
        "Synthetic Plains",
        vec![CardType::Land],
    ));
    catalog.add(CardDef::new(
        "synthetic-bear",
        "Synthetic Bear",
        vec![CardType::Creature],
    ));
    Arc::new(catalog)
}

fn generate_played_replay(
    player_count: usize,
    decision_count: usize,
) -> (ReplayFile, Arc<SimpleCatalog>) {
    let catalog = make_synthetic_catalog();
    let config = FormatConfig {
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count,
        ..Default::default()
    };
    let mut deck = Vec::new();
    for _ in 0..20 {
        deck.push("synthetic-plains".to_string());
    }
    for _ in 0..20 {
        deck.push("synthetic-bear".to_string());
    }
    let decks = vec![deck; player_count];
    let mut game = Game::new(
        config,
        mtg_core::SeatDeck::from_mains(decks),
        42 + player_count as u64,
        catalog.clone(),
    )
    .expect("game new");
    game.advance();

    let mut rng = Rng::seed_from_u64(12345 + player_count as u64);
    for _ in 0..decision_count {
        if matches!(game.pending_request, Some(DecisionRequest::GameOver(_)))
            || game.pending_request.is_none()
        {
            break;
        }
        let dec = generate_legal_decision(&game, &mut rng).expect("legal decision");
        game.submit(dec).expect("submit");
        game.advance();
    }

    let file = game.to_replay_file();
    (file, catalog)
}

#[test]
fn timeline_length_equals_decision_count_and_frames_match_replay() {
    let (file, catalog) = generate_played_replay(2, 70);
    assert_eq!(file.decisions.len(), 70);

    let session =
        ReplaySession::new("test-session".to_string(), file.clone(), catalog.clone()).unwrap();

    assert_eq!(session.timeline.len(), file.decisions.len());

    for k in 0..=file.decisions.len() {
        let frame_game = session.get_frame(k).unwrap();
        let expected_game = replay(&file, catalog.clone(), Some(k)).unwrap();

        assert_eq!(
            frame_game.full_view(),
            expected_game.full_view(),
            "Full view mismatch at step {k}"
        );

        for seat in 0..file.config.player_count {
            assert_eq!(
                frame_game.seat_view(seat),
                expected_game.seat_view(seat),
                "Seat {seat} view mismatch at step {k}"
            );
        }
    }
}

#[test]
fn seat_frame_hides_other_seats_hands() {
    let (file, catalog) = generate_played_replay(2, 20);
    let session = ReplaySession::new("test-hide".to_string(), file, catalog).unwrap();

    for k in 0..session.total_steps {
        let frame_game = session.get_frame(k).unwrap();
        for viewer_seat in 0..session.player_count {
            let seat_view = frame_game.seat_view(viewer_seat);
            for p in &seat_view.players {
                if p.seat == viewer_seat {
                    assert!(
                        p.hand.is_some(),
                        "Viewer seat {viewer_seat} hand should be visible at step {k}"
                    );
                } else {
                    assert!(
                        p.hand.is_none(),
                        "Seat {}'s hand should be hidden from viewer {viewer_seat} at step {k}",
                        p.seat
                    );
                }
            }
        }
    }
}

#[test]
fn three_and_four_seat_replays_work_correctly() {
    for seats in [3, 4] {
        let (file, catalog) = generate_played_replay(seats, 60);
        assert_eq!(file.config.player_count, seats);
        let session =
            ReplaySession::new(format!("test-multi-{seats}"), file.clone(), catalog.clone())
                .unwrap();

        assert_eq!(session.timeline.len(), file.decisions.len());
        assert_eq!(session.player_count, seats);

        for k in (0..=file.decisions.len()).step_by(5) {
            let frame_game = session.get_frame(k).unwrap();
            let expected_game = replay(&file, catalog.clone(), Some(k)).unwrap();

            assert_eq!(frame_game.full_view(), expected_game.full_view());
            for seat in 0..seats {
                let seat_view = frame_game.seat_view(seat);
                assert_eq!(seat_view, expected_game.seat_view(seat));

                for p in &seat_view.players {
                    if p.seat == seat {
                        assert!(p.hand.is_some());
                    } else {
                        assert!(p.hand.is_none());
                    }
                }
            }
        }
    }
}

#[test]
fn checkpoints_make_frame_10000_answer_fast() {
    let mut catalog = SimpleCatalog::new();
    catalog.add(CardDef::new(
        "synthetic-plains",
        "Synthetic Plains",
        vec![CardType::Land],
    ));
    let cat = Arc::new(catalog);

    let config = FormatConfig {
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 100_000,
        player_count: 2,
        ..Default::default()
    };
    let decks = vec![
        vec!["synthetic-plains".to_string(); 15_000],
        vec!["synthetic-plains".to_string(); 15_000],
    ];

    let mut decisions = Vec::with_capacity(10_005);
    decisions.push(Decision::Keep);
    decisions.push(Decision::Keep);
    for _ in 0..10_000 {
        decisions.push(Decision::PassPriority);
    }

    let file = ReplayFile {
        format_version: 1,
        engine_version: mtg_core::ENGINE_VERSION.to_string(),
        config,
        decks,
        commanders: Vec::new(),
        companions: Vec::new(),
        sideboards: Vec::new(),
        stickers: Vec::new(),
        circles: Vec::new(),
        attraction_lights: Vec::new(),
        commander_colors: Vec::new(),
        seed: 99999,
        decisions,
    };

    let session = ReplaySession::new("test-10k".to_string(), file, cat).unwrap();
    assert_eq!(session.total_steps, 10_002);

    let start = Instant::now();
    let frame_game = session.get_frame(10_000).unwrap();
    let duration = start.elapsed();

    assert_eq!(frame_game.full_view().decision_index, 10_000);
    assert!(
        duration < Duration::from_millis(100),
        "Frame 10,000 took {:?}, expected < 100ms",
        duration
    );
}

#[test]
fn session_expires_after_one_hour_without_use() {
    let (file, catalog) = generate_played_replay(2, 5);
    let session = ReplaySession::new("test-ttl".to_string(), file, catalog).unwrap();

    let registry = ReplayRegistry::default();
    let id = registry.insert(session);

    let start = Instant::now();
    assert!(registry.get_at(&id, start).is_some());
    let later = start + Duration::from_secs(3599);
    assert!(registry.get_at(&id, later).is_some());

    let expired = later + Duration::from_secs(3601);
    assert!(registry.get_at(&id, expired).is_none());
    assert!(registry.get_at(&id, later).is_none());
}

async fn call_api(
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

#[tokio::test(flavor = "multi_thread")]
async fn replay_http_api_endpoints_work_end_to_end() {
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

    let (status, _) = call_api(&app, "POST", "/api/cards/update", None).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let mut ready = false;
    for _ in 0..1200 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (_, status) = call_api(&app, "GET", "/api/cards/status", None).await;
        if status["state"] == "ready" {
            ready = true;
            break;
        }
    }
    assert!(ready, "card data not ready");

    let config = FormatConfig {
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count: 2,
        ..Default::default()
    };
    let decks = vec![
        vec!["00000000-0000-0000-0000-000000000002".to_string(); 40],
        vec!["00000000-0000-0000-0000-000000000002".to_string(); 40],
    ];
    let replay_file = ReplayFile {
        format_version: 1,
        engine_version: mtg_core::ENGINE_VERSION.to_string(),
        config,
        decks,
        commanders: Vec::new(),
        companions: Vec::new(),
        sideboards: Vec::new(),
        stickers: Vec::new(),
        circles: Vec::new(),
        attraction_lights: Vec::new(),
        commander_colors: Vec::new(),
        seed: 777,
        decisions: vec![
            Decision::Keep,
            Decision::Keep,
            Decision::PassPriority,
            Decision::PassPriority,
        ],
    };

    let (status, resp) = call_api(
        &app,
        "POST",
        "/api/replays",
        Some(serde_json::to_value(&replay_file).unwrap()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let replay_id = resp["replayId"].as_str().unwrap().to_string();
    assert_eq!(resp["playerCount"], 2);
    assert_eq!(resp["totalSteps"], 4);

    let (status, timeline) = call_api(
        &app,
        "GET",
        &format!("/api/replays/{replay_id}/timeline"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let timeline_arr = timeline.as_array().unwrap();
    assert_eq!(timeline_arr.len(), 4);
    assert_eq!(timeline_arr[0]["label"], "Keep hand");
    assert_eq!(timeline_arr[2]["label"], "Pass priority");

    let (status, frame) = call_api(
        &app,
        "GET",
        &format!("/api/replays/{replay_id}/frame?at=2&view=full"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(frame["at"], 2);
    assert_eq!(frame["totalSteps"], 4);
    assert!(frame["decisionRequest"].is_object());

    let (status, frame_seat0) = call_api(
        &app,
        "GET",
        &format!("/api/replays/{replay_id}/frame?at=2&view=0"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (status, frame_seat1) = call_api(
        &app,
        "GET",
        &format!("/api/replays/{replay_id}/frame?at=2&view=1"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let deciding_seat = timeline_arr[2]["decidingSeat"].as_u64().unwrap() as usize;
    if deciding_seat == 0 {
        assert!(frame_seat0["decisionRequest"].is_object());
        assert!(frame_seat1["decisionRequest"].is_null());
    } else {
        assert!(frame_seat0["decisionRequest"].is_null());
        assert!(frame_seat1["decisionRequest"].is_object());
    }

    let (status, _) = call_api(
        &app,
        "GET",
        &format!("/api/replays/{replay_id}/frame?at=999"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = call_api(
        &app,
        "GET",
        &format!("/api/replays/{replay_id}/frame?at=0&view=invalid"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = call_api(&app, "GET", "/api/replays/no-such-id/timeline", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let mut finished = replay_file.clone();
    finished.decisions = vec![
        Decision::Keep,
        Decision::Keep,
        Decision::Concede { seat: 1 },
    ];
    let (status, resp) = call_api(
        &app,
        "POST",
        "/api/replays",
        Some(serde_json::to_value(&finished).unwrap()),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);
    let finished_id = resp["replayId"].as_str().unwrap().to_string();
    for view in ["full", "0", "1"] {
        let (status, frame) = call_api(
            &app,
            "GET",
            &format!("/api/replays/{finished_id}/frame?at=3&view={view}"),
            None,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(
            frame["decisionRequest"]["kind"], "gameOver",
            "the end of a replay shows its result from the view {view}"
        );
    }
}
