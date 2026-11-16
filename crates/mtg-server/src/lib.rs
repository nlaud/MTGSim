//! MTGSim local server router and handlers.

use axum::{Router, http::StatusCode, response::Json, routing::get};
use serde::Serialize;
use std::path::Path;
use tower_http::services::{ServeDir, ServeFile};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VersionResponse {
    engine_version: &'static str,
}

async fn version_handler() -> Json<VersionResponse> {
    Json(VersionResponse {
        engine_version: mtg_core::ENGINE_VERSION,
    })
}

async fn api_not_found() -> StatusCode {
    StatusCode::NOT_FOUND
}

/// Constructs the application router serving `/api` and static files from `web_dir`.
pub fn app(web_dir: &Path) -> Router {
    let index_file = web_dir.join("index.html");
    let static_service = ServeDir::new(web_dir).fallback(ServeFile::new(index_file));

    let api_router = Router::new()
        .route("/version", get(version_handler))
        .fallback(api_not_found);

    Router::new()
        .nest("/api", api_router)
        .fallback_service(static_service)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use http_body_util::BodyExt;
    use serde_json::Value;
    use std::fs;
    use tempfile::tempdir;
    use tower::ServiceExt;

    #[tokio::test]
    async fn test_version_endpoint() {
        let temp = tempdir().expect("failed to create tempdir");
        fs::write(
            temp.path().join("index.html"),
            "<html><body>mtg</body></html>",
        )
        .expect("failed to write index.html");

        let app = app(temp.path());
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
    async fn test_unknown_api_path_returns_404_not_html() {
        let temp = tempdir().expect("failed to create tempdir");
        let html_content = "<html><body>fallback index</body></html>";
        fs::write(temp.path().join("index.html"), html_content)
            .expect("failed to write index.html");

        let app = app(temp.path());
        let request = Request::builder()
            .uri("/api/unknown")
            .body(Body::empty())
            .expect("failed to build request");

        let response = app
            .oneshot(request)
            .await
            .expect("failed to execute request");
        assert_eq!(response.status(), StatusCode::NOT_FOUND);

        let body_bytes = response
            .into_body()
            .collect()
            .await
            .expect("failed to read body")
            .to_bytes();
        let body_str = String::from_utf8_lossy(&body_bytes);
        assert!(!body_str.contains("fallback index"));
    }

    #[tokio::test]
    async fn test_serves_static_file() {
        let temp = tempdir().expect("failed to create tempdir");
        fs::write(temp.path().join("index.html"), "<html>fallback</html>")
            .expect("failed to write index.html");
        fs::write(temp.path().join("test.txt"), "hello mtgsim").expect("failed to write test.txt");

        let app = app(temp.path());
        let request = Request::builder()
            .uri("/test.txt")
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
        assert_eq!(body_bytes.as_ref(), b"hello mtgsim");
    }

    #[tokio::test]
    async fn test_unknown_route_falls_back_to_index_html() {
        let temp = tempdir().expect("failed to create tempdir");
        let html_content = "<html><body>root app shell</body></html>";
        fs::write(temp.path().join("index.html"), html_content)
            .expect("failed to write index.html");

        let app = app(temp.path());
        let request = Request::builder()
            .uri("/some/random/nested/route")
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
        assert_eq!(body_bytes.as_ref(), html_content.as_bytes());
    }
}
