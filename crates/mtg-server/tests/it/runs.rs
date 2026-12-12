//! Tests for run folders, uploaded packs and `.mtgr` uploads: listing, filters, paging, opening
//! one game as a replay session, and keeping run names inside the runs directory.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use fake_scryfall::FakeScryfallServer;
use http_body_util::BodyExt;
use mtg_core::{Decision, ENGINE_VERSION, FormatConfig, Qty, ReplayFile};
use mtg_replay::{PackHeader, PackReader, PackWriter, ReplayMeta, encode_replay};
use mtg_server::runs::{GamesQuery, page_games};
use mtg_server::{ServerOptions, app_with_options};
use serde_json::Value;
use std::path::Path;
use std::time::{Duration, Instant};
use tower::ServiceExt;

fn config(player_count: usize) -> FormatConfig {
    FormatConfig {
        starting_life: Qty::from(20),
        starting_hand_size: 7,
        max_hand_size: 7,
        player_count,
        ..Default::default()
    }
}

/// A short game of invented cards: every seat keeps, then everybody passes.
fn decisions(player_count: usize) -> Vec<Decision> {
    let mut list = vec![Decision::Keep; player_count];
    list.extend(vec![Decision::PassPriority; player_count * 2]);
    list
}

fn meta(game: u64, seats: usize, winner: Option<usize>, turns: u32, capped: bool) -> ReplayMeta {
    ReplayMeta {
        game,
        seed: 1000 + game,
        decks: (0..seats as u32).collect(),
        bots: vec!["heuristic".to_string(); seats],
        placements: (0..seats)
            .map(|s| {
                if winner == Some(s) {
                    1
                } else if winner.is_some() {
                    2
                } else {
                    1
                }
            })
            .collect(),
        starting_player: 0,
        turns,
        decisions: decisions(seats).len() as u32,
        mulligans: vec![0; seats],
        capped,
        engine_error: false,
    }
}

fn header(seats: usize) -> PackHeader {
    let deck = vec!["synthetic-plains".to_string(); 40];
    PackHeader::new(
        ENGINE_VERSION.to_string(),
        config(seats),
        vec![deck; seats],
        vec!["heuristic".to_string()],
    )
    .with_deck_names(
        ["red", "green", "blue"]
            .iter()
            .map(|n| n.to_string())
            .take(seats)
            .collect(),
    )
}

/// Writes a pack of 3 seat games: games 0..6 with different winners, turns and caps.
fn write_run(dir: &Path, name: &str) {
    let run = dir.join(name);
    std::fs::create_dir_all(&run).unwrap();
    std::fs::write(
        run.join("summary.json"),
        r#"{"run": {"stopped": false}, "stats": {"games": 1000}}"#,
    )
    .unwrap();
    let mut writer = PackWriter::create(run.join("replays.mtgpack"), header(3)).unwrap();
    let rows = [
        (Some(0), 5, false),
        (Some(1), 9, false),
        (Some(2), 12, false),
        (None, 60, true),
        (Some(1), 20, false),
        (Some(1), 7, false),
    ];
    for (n, (winner, turns, capped)) in rows.into_iter().enumerate() {
        writer
            .write_game(&meta(n as u64, 3, winner, turns, capped), &decisions(3))
            .unwrap();
    }
    writer.finish().unwrap();
}

async fn call(
    app: &axum::Router,
    method: &str,
    uri: &str,
    body: Option<(&str, Vec<u8>)>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    let body = match body {
        Some((content_type, bytes)) => {
            builder = builder.header("Content-Type", content_type);
            Body::from(bytes)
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
    TestApp {
        app,
        runs,
        _dirs: vec![web, cache, data],
        _fake: fake,
    }
}

fn games(page: &Value) -> Vec<u64> {
    page["games"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["game"].as_u64().unwrap())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn runs_list_filter_page_and_open_a_three_seat_game() {
    let t = start().await;
    write_run(t.runs.path(), "alpha");
    // A folder without a pack and a stray file are not runs.
    std::fs::create_dir_all(t.runs.path().join("empty")).unwrap();
    std::fs::write(t.runs.path().join("notes.txt"), "x").unwrap();

    let (status, list) = call(&t.app, "GET", "/api/runs", None).await;
    assert_eq!(status, StatusCode::OK);
    let list = list.as_array().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["name"], "alpha");
    assert_eq!(list[0]["games"], 1000);
    assert_eq!(list[0]["keptGames"], 6);
    assert_eq!(list[0]["decks"], 3);
    assert_eq!(list[0]["playerCount"], 3);
    assert!(list[0]["date"].as_u64().unwrap() > 0);
    assert_eq!(list[0]["unfinished"], false);

    // A run without summary.json is still running or stopped early.
    std::fs::remove_file(t.runs.path().join("alpha").join("summary.json")).unwrap();
    let (_, list) = call(&t.app, "GET", "/api/runs", None).await;
    assert_eq!(list[0]["unfinished"], true);
    assert_eq!(list[0]["games"], 6);
    write_run(t.runs.path(), "alpha");

    let (_, info) = call(&t.app, "GET", "/api/runs/alpha", None).await;
    assert_eq!(info["gameCount"], 6);
    assert_eq!(info["run"], "alpha");
    assert_eq!(info["deckSizes"], serde_json::json!([40, 40, 40]));
    assert_eq!(
        info["deckNames"],
        serde_json::json!(["red", "green", "blue"])
    );

    let get = |q: &'static str| {
        let app = t.app.clone();
        async move { call(&app, "GET", &format!("/api/runs/alpha/games{q}"), None).await }
    };
    let (_, all) = get("").await;
    assert_eq!(all["total"], 6);
    assert_eq!(games(&all), vec![0, 1, 2, 3, 4, 5]);
    assert_eq!(all["games"][0]["placements"], serde_json::json!([1, 2, 2]));

    let (_, page) = get("?offset=2&limit=2").await;
    assert_eq!(page["total"], 6);
    assert_eq!(games(&page), vec![2, 3]);

    let (_, won1) = get("?winner=1").await;
    assert_eq!(games(&won1), vec![1, 4, 5]);
    let (_, nobody) = get("?winner=none").await;
    assert_eq!(games(&nobody), vec![3]);
    let (_, turns) = get("?turns_min=8&turns_max=20").await;
    assert_eq!(games(&turns), vec![1, 2, 4]);
    let (_, capped) = get("?capped=true").await;
    assert_eq!(games(&capped), vec![3]);
    let (_, uncapped_w1) = get("?capped=false&winner=1&turns_max=10").await;
    assert_eq!(games(&uncapped_w1), vec![1, 5]);
    let (_, deck) = get("?deck=2").await;
    assert_eq!(deck["total"], 6);
    // A matchup: every game seats the three decks once, so it has no mirror.
    let (_, matchup) = get("?deck=0&vs=2").await;
    assert_eq!(matchup["total"], 6);
    let (_, mirror) = get("?deck=1&vs=1").await;
    assert_eq!(mirror["total"], 0);
    let (status, _) = get("?winner=abc").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // Opening a game makes a replay session that steps through all 3 seats.
    let (status, opened) = call(&t.app, "POST", "/api/runs/alpha/games/2/open", None).await;
    assert_eq!(status, StatusCode::CREATED, "{opened}");
    assert_eq!(opened["playerCount"], 3);
    assert_eq!(opened["totalSteps"], 9);
    let id = opened["replayId"].as_str().unwrap();
    let (status, frame) = call(
        &t.app,
        "GET",
        &format!("/api/replays/{id}/frame?at=4&view=2"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(frame["totalSteps"], 9);
    let (status, file) = call(&t.app, "GET", &format!("/api/replays/{id}/file"), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(file["seed"], 1002);
    assert_eq!(file["decisions"].as_array().unwrap().len(), 9);

    let (status, _) = call(&t.app, "POST", "/api/runs/alpha/games/99/open", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test(flavor = "multi_thread")]
async fn run_names_cannot_leave_the_runs_directory() {
    let t = start().await;
    write_run(t.runs.path(), "alpha");
    // A pack next to the runs directory must stay out of reach.
    let outside = t.runs.path().parent().unwrap().join("outside-run-test");
    write_run(t.runs.path().parent().unwrap(), "outside-run-test");

    for name in [
        "..",
        "%2e%2e",
        "..%2foutside-run-test",
        "a%2fb",
        "a%5cb",
        ".",
        "%00",
    ] {
        let (status, _) = call(&t.app, "GET", &format!("/api/runs/{name}/games"), None).await;
        assert!(
            status == StatusCode::BAD_REQUEST || status == StatusCode::NOT_FOUND,
            "{name}: {status}"
        );
        let (status, _) = call(
            &t.app,
            "POST",
            &format!("/api/runs/{name}/games/0/open"),
            None,
        )
        .await;
        assert!(
            status == StatusCode::BAD_REQUEST || status == StatusCode::NOT_FOUND,
            "{name}: {status}"
        );
    }
    let (status, _) = call(&t.app, "GET", "/api/runs/missing/games", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    std::fs::remove_dir_all(outside).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn uploads_take_json_mtgr_and_mtgpack() {
    let t = start().await;
    let file = ReplayFile {
        format_version: 1,
        engine_version: ENGINE_VERSION.to_string(),
        config: config(2),
        decks: vec![vec!["synthetic-plains".to_string(); 40]; 2],
        commanders: Vec::new(),
        companions: Vec::new(),
        sideboards: Vec::new(),
        stickers: Vec::new(),
        circles: Vec::new(),
        commander_colors: Vec::new(),
        seed: 5,
        decisions: decisions(2),
    };
    let octet = "application/octet-stream";

    let (status, json) = call(
        &t.app,
        "POST",
        "/api/replays",
        Some(("application/json", serde_json::to_vec(&file).unwrap())),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{json}");
    assert_eq!(json["totalSteps"], 6);

    let (status, mtgr) = call(
        &t.app,
        "POST",
        "/api/replays",
        Some((octet, encode_replay(&file))),
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{mtgr}");
    assert_eq!(mtgr["playerCount"], 2);
    assert_eq!(mtgr["totalSteps"], 6);

    let (status, _) = call(
        &t.app,
        "POST",
        "/api/replays",
        Some((octet, b"MTGR garbage".to_vec())),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = call(
        &t.app,
        "POST",
        "/api/replays",
        Some((octet, b"nope".to_vec())),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    // A pack of 4 seat games answers with its header, then lists and opens its games.
    let pack_path = t.runs.path().join("upload.mtgpack");
    let mut writer = PackWriter::create(&pack_path, header(4)).unwrap();
    for n in 0..3u64 {
        writer
            .write_game(
                &meta(n, 4, Some(n as usize), 6 + n as u32, false),
                &decisions(4),
            )
            .unwrap();
    }
    writer.finish().unwrap();
    let bytes = std::fs::read(&pack_path).unwrap();
    let (status, info) = call(&t.app, "POST", "/api/replays", Some((octet, bytes))).await;
    assert_eq!(status, StatusCode::CREATED, "{info}");
    assert_eq!(info["gameCount"], 3);
    assert_eq!(info["playerCount"], 4);
    let pack_id = info["packId"].as_str().unwrap();

    let (_, page) = call(
        &t.app,
        "GET",
        &format!("/api/packs/{pack_id}/games?winner=3"),
        None,
    )
    .await;
    assert_eq!(page["total"], 0);
    let (_, page) = call(
        &t.app,
        "GET",
        &format!("/api/packs/{pack_id}/games?winner=2"),
        None,
    )
    .await;
    assert_eq!(games(&page), vec![2]);

    let (status, opened) = call(
        &t.app,
        "POST",
        &format!("/api/packs/{pack_id}/games/1/open"),
        None,
    )
    .await;
    assert_eq!(status, StatusCode::CREATED, "{opened}");
    assert_eq!(opened["playerCount"], 4);
    assert_eq!(opened["totalSteps"], 12);

    let (status, _) = call(&t.app, "GET", "/api/packs/pack_missing/games", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

/// The game list pages through the in-memory index: a run of 100,000 games lists any page and
/// applies filters in well under a second, and only one page leaves the server.
#[test]
fn game_list_stays_fast_for_100000_games() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("replays.mtgpack");
    let mut writer = PackWriter::create(&path, header(2)).unwrap();
    for n in 0..100_000u64 {
        let winner = (n % 2) as usize;
        let mut m = meta(n, 2, Some(winner), 3 + (n % 40) as u32, n % 97 == 0);
        m.decisions = 0;
        writer.write_game(&m, &[]).unwrap();
    }
    writer.finish().unwrap();

    let pack = PackReader::open(&path).unwrap();
    assert_eq!(pack.record_count(), 100_000);

    let started = Instant::now();
    let page = page_games(
        &pack,
        &GamesQuery {
            offset: Some(99_900),
            limit: Some(50),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(page.total, 100_000);
    assert_eq!(page.games.len(), 50);
    assert_eq!(page.games[0].game, 99_900);

    let filtered = page_games(
        &pack,
        &GamesQuery {
            winner: Some("1".to_string()),
            turns_min: Some(10),
            turns_max: Some(20),
            capped: Some(false),
            limit: Some(500),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(filtered.total > 0 && filtered.total < 100_000);
    assert_eq!(filtered.games.len(), 500);
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "paging took {:?}",
        started.elapsed()
    );
}
