//! Sends requests through the real router, without opening a network port.

use axum::{
    body::{Body, to_bytes},
    http::{HeaderValue, Request, Response, StatusCode, header},
};
use miway_backend::{api, config::Config};
use serde_json::{Value, json};
use tower::ServiceExt;

const FRONTEND: &str = "https://frontend.example";

async fn send(method: &str, path: &str, origin: &str) -> Response<Body> {
    let config = Config {
        port: 0,
        allowed_origins: vec![HeaderValue::from_static(FRONTEND)],
    };
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::ORIGIN, origin)
        .body(Body::empty())
        .unwrap();
    api::router(&config).oneshot(request).await.unwrap()
}

async fn json_body(response: Response<Body>) -> Value {
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn live_reports_ok_and_is_never_cached() {
    let response = send("GET", "/api/health/live", FRONTEND).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(json_body(response).await, json!({ "status": "ok" }));
}

#[tokio::test]
async fn unknown_address_uses_the_shared_error_format() {
    let response = send("GET", "/api/nope", FRONTEND).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await,
        json!({ "error": {
            "code": "NOT_FOUND",
            "message": "This address does not exist.",
            "retryable": false
        }})
    );
}

#[tokio::test]
async fn wrong_method_uses_the_shared_error_format() {
    let response = send("POST", "/api/health/live", FRONTEND).await;
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "METHOD_NOT_ALLOWED"
    );
}

#[tokio::test]
async fn only_configured_origins_are_allowed() {
    let allowed = send("GET", "/api/health/live", FRONTEND).await;
    assert_eq!(
        allowed.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
        FRONTEND
    );

    let other = send("GET", "/api/health/live", "https://other.example").await;
    assert!(
        !other
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
    );
}
