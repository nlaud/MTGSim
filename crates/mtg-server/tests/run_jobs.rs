//! Runs that the server starts: a three seat run to its summary, stopping a run, renaming and
//! deleting a run, and the requests the server refuses.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use fake_scryfall::FakeScryfallServer;
use http_body_util::BodyExt;
use mtg_server::{ServerOptions, app_with_options};
use serde_json::{Value, json};
use std::time::{Duration, Instant};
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
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

struct TestApp {
    app: axum::Router,
    runs: tempfile::TempDir,
    _dirs: Vec<tempfile::TempDir>,
    _fake: FakeScryfallServer,
}

const DECKS: [&str; 3] = ["Forest One", "Forest Two", "Forest Three"];

/// A server with card data and three decks of invented cards.
async fn start() -> TestApp {
    let fake = FakeScryfallServer::start(0).await.expect("fake server");
    let web = tempfile::tempdir().unwrap();
    std::fs::write(web.path().join("index.html"), "<html></html>").unwrap();
    let cache = tempfile::tempdir().unwrap();
    let data = tempfile::tempdir().unwrap();
    let runs = tempfile::tempdir().unwrap();
    let app = app_with_options(ServerOptions {
        web_dir: web.path().to_path_buf(),
        cache_dir: cache.path().to_path_buf(),
        data_dir: data.path().to_path_buf(),
        scryfall_api_base: Some(fake.base_url()),
        runs_dir: runs.path().to_path_buf(),
    });
    let (status, _) = call(&app, "POST", "/api/cards/update", None).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let mut ready = false;
    for _ in 0..1200 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (_, s) = call(&app, "GET", "/api/cards/status", None).await;
        if s["state"] == "ready" {
            ready = true;
            break;
        }
    }
    assert!(ready, "card data not ready");
    for name in DECKS {
        let (status, _) = call(
            &app,
            "POST",
            "/api/decks",
            Some(json!({
                "name": name,
                "format": "modern",
                "text": "20 Synthetic Forest\n20 Synthetic Trampler",
            })),
        )
        .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    TestApp {
        app,
        runs,
        _dirs: vec![web, cache, data],
        _fake: fake,
    }
}

fn run_request(name: &str, games: u64) -> Value {
    json!({
        "name": name,
        "decks": ["forest-one", "forest-two", "forest-three"],
        "bots": ["heuristic", "random", "heuristic"],
        "players": 3,
        "format": "freeform",
        "games": games,
        "seed": 7,
        "keep": "all",
    })
}

/// Waits until the run has a summary, and returns its status.
async fn wait_for_report(app: &axum::Router, name: &str) -> Value {
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        let (status, body) = call(app, "GET", &format!("/api/runs/{name}/status"), None).await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert!(body["error"].is_null(), "the run failed: {body}");
        if !body["report"].is_null() && body["progress"].is_null() {
            return body;
        }
        assert!(Instant::now() < deadline, "the run never finished: {body}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_three_seat_run_plays_to_its_summary_and_can_be_deleted() {
    let t = start().await;
    let (status, started) = call(&t.app, "POST", "/api/runs", Some(run_request("pod", 9))).await;
    assert_eq!(status, StatusCode::CREATED, "{started}");
    assert_eq!(started["progress"]["total"], 9);

    let body = wait_for_report(&t.app, "pod").await;
    let report = &body["report"];
    assert_eq!(report["run"]["players"], 3);
    assert_eq!(report["run"]["stopped"], false);
    assert_eq!(report["stats"]["games"], 9);
    let decks = report["stats"]["decks"].as_array().unwrap();
    assert_eq!(decks.len(), 3, "{report}");
    let mut seats = 0;
    for deck in decks {
        let place = deck["avg_placement"].as_f64().unwrap();
        assert!((1.0..=3.0).contains(&place), "{deck}");
        // Every seat finishes first, second or third.
        let counts: Vec<u64> = deck["placement_counts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c.as_u64().unwrap())
            .collect();
        assert!(counts.len() <= 3, "{deck}");
        seats += counts.iter().sum::<u64>();
    }
    assert_eq!(seats, 27, "9 games of 3 seats");
    // Three decks make three pairs.
    assert_eq!(report["stats"]["matchups"].as_array().unwrap().len(), 3);
    assert_eq!(report["stats"]["turn_order"].as_array().unwrap().len(), 3);

    let (_, list) = call(&t.app, "GET", "/api/runs", None).await;
    assert_eq!(list[0]["name"], "pod");
    assert_eq!(list[0]["games"], 9);
    assert_eq!(list[0]["keptGames"], 9);
    assert_eq!(list[0]["playerCount"], 3);
    assert_eq!(list[0]["unfinished"], false);
    assert!(list[0]["progress"].is_null());
    let (status, page) = call(&t.app, "GET", "/api/runs/pod/games?limit=50", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["total"], 9);

    // A name can be used once.
    let (status, _) = call(&t.app, "POST", "/api/runs", Some(run_request("pod", 9))).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // A rename moves the folder, and the games follow it, also after the pack was opened.
    let rename = |name: &str| Some(json!({ "name": name }));
    let (status, _) = call(&t.app, "PATCH", "/api/runs/pod", rename("pod-2")).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!t.runs.path().join("pod").exists());
    let (_, list) = call(&t.app, "GET", "/api/runs", None).await;
    assert_eq!(list[0]["name"], "pod-2");
    assert_eq!(list[0]["games"], 9);
    let (status, page) = call(&t.app, "GET", "/api/runs/pod-2/games?limit=50", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(page["total"], 9);
    let (status, _) = call(&t.app, "GET", "/api/runs/pod/games?limit=50", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // A change of case only is a rename too, on every file system.
    let (status, body) = call(&t.app, "PATCH", "/api/runs/pod-2", rename("Pod-2")).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, list) = call(&t.app, "GET", "/api/runs", None).await;
    assert_eq!(list[0]["name"], "Pod-2");

    // A name that is taken or not valid keeps the run where it is.
    std::fs::create_dir(t.runs.path().join("taken")).unwrap();
    let (status, body) = call(&t.app, "PATCH", "/api/runs/Pod-2", rename("taken")).await;
    assert_eq!(status, StatusCode::CONFLICT, "{body}");
    for bad in ["../escape", "trailing.", ""] {
        let (status, body) = call(&t.app, "PATCH", "/api/runs/Pod-2", rename(bad)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}: {body}");
        assert!(
            body["error"].as_str().unwrap().contains("Run names"),
            "{body}"
        );
    }
    let (status, _) = call(&t.app, "PATCH", "/api/runs/no-such-run", rename("other")).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(t.runs.path().join("Pod-2").is_dir());

    let (status, _) = call(&t.app, "DELETE", "/api/runs/Pod-2", None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(!t.runs.path().join("Pod-2").exists());
    let (_, list) = call(&t.app, "GET", "/api/runs", None).await;
    assert!(
        list.as_array()
            .unwrap()
            .iter()
            .all(|r| r["name"] != "Pod-2"),
        "{list}"
    );
    let (status, _) = call(&t.app, "DELETE", "/api/runs/Pod-2", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_stopped_run_keeps_the_games_it_played() {
    let t = start().await;
    let (status, _) = call(
        &t.app,
        "POST",
        "/api/runs",
        Some(run_request("long", 1_000_000)),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED);

    // While it plays, the run is in the list with its progress, and cannot be deleted.
    let (_, list) = call(&t.app, "GET", "/api/runs", None).await;
    assert_eq!(list[0]["name"], "long");
    assert_eq!(list[0]["progress"]["total"], 1_000_000);
    assert_eq!(list[0]["unfinished"], false);
    let (status, _) = call(&t.app, "DELETE", "/api/runs/long", None).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = call(
        &t.app,
        "PATCH",
        "/api/runs/long",
        Some(json!({ "name": "longer" })),
    )
    .await;
    assert_eq!(status, StatusCode::CONFLICT);
    // One run plays at a time.
    let (status, _) = call(&t.app, "POST", "/api/runs", Some(run_request("second", 5))).await;
    assert_eq!(status, StatusCode::CONFLICT);

    let (status, progress) = call(&t.app, "POST", "/api/runs/long/stop", None).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(progress["stopping"], true);

    let body = wait_for_report(&t.app, "long").await;
    let report = &body["report"];
    assert_eq!(report["run"]["stopped"], true);
    assert_eq!(report["run"]["games"], 1_000_000);
    let played = report["stats"]["games"].as_u64().unwrap();
    assert!(played < 1_000_000, "{played}");
    let (_, list) = call(&t.app, "GET", "/api/runs", None).await;
    assert_eq!(list[0]["stopped"], true);
    assert_eq!(list[0]["games"], played);
    assert_eq!(list[0]["keptGames"], played);
    let (status, _) = call(&t.app, "POST", "/api/runs/long/stop", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_run_requests_are_refused() {
    let t = start().await;
    let with = |change: Value| {
        let mut req = run_request("bad", 3);
        for (k, v) in change.as_object().unwrap() {
            req[k] = v.clone();
        }
        req
    };
    for (change, expect) in [
        (json!({"name": "../escape"}), "Run names"),
        (json!({"name": "trailing."}), "Run names"),
        (json!({"bots": ["stdio:python bot.py"]}), "Unknown bot"),
        (json!({"decks": ["../../secret"]}), "Invalid deck slug"),
        (json!({"decks": ["no-such-deck"]}), "not found"),
        (json!({"games": 0}), "1 to"),
        (json!({"players": 9}), "--players"),
        (json!({"players": 1}), "--players"),
        (json!({"keep": "sometimes"}), "keep"),
    ] {
        let (status, body) = call(&t.app, "POST", "/api/runs", Some(with(change.clone()))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{change}: {body}");
        let message = body["error"].as_str().unwrap();
        assert!(message.contains(expect), "{change}: {message}");
    }
    assert!(
        std::fs::read_dir(t.runs.path()).unwrap().next().is_none(),
        "a refused run leaves no folder"
    );
}
