//! The card name search behind the autocomplete of a card name choice (rule 201.4).

use axum::body::Body;
use axum::http::{Request, StatusCode};
use fake_scryfall::FakeScryfallServer;
use http_body_util::BodyExt;
use mtg_server::{ServerOptions, app_with_options};
use serde_json::Value;
use std::time::Duration;
use tower::ServiceExt;

async fn call(app: &axum::Router, method: &str, uri: &str) -> (StatusCode, Value) {
    let request = Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(request).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

/// The names that a search answers with.
async fn names(app: &axum::Router, uri: &str) -> Vec<String> {
    let (status, body) = call(app, "GET", uri).await;
    assert_eq!(status, StatusCode::OK, "{uri}");
    body.as_array()
        .expect("a list of results")
        .iter()
        .map(|item| item["name"].as_str().expect("a name").to_string())
        .collect()
}

#[tokio::test]
async fn the_search_lists_only_names_the_filter_accepts() {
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
    let (status, _) = call(&app, "POST", "/api/cards/update").await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let mut ready = false;
    for _ in 0..1200 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let (_, status) = call(&app, "GET", "/api/cards/status").await;
        if status["state"] == "ready" {
            ready = true;
            break;
        }
    }
    assert!(ready, "card data never became ready");

    let all = names(&app, "/api/cards/search?q=Synthetic%20F&limit=50").await;
    assert!(all.iter().any(|name| name == "Synthetic Forest"), "{all:?}");

    // `{"not":{"hasType":"land"}}`
    let nonland = names(
        &app,
        "/api/cards/search?q=Synthetic%20F&limit=50&filter=%7B%22not%22%3A%7B%22hasType%22%3A%22land%22%7D%7D",
    )
    .await;
    assert!(!nonland.is_empty());
    assert!(
        !nonland.iter().any(|name| name == "Synthetic Forest"),
        "{nonland:?}"
    );

    let (status, _) = call(&app, "GET", "/api/cards/search?q=a&filter=nonsense").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}
