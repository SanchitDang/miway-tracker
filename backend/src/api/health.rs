use axum::{
    Json,
    http::{HeaderName, HeaderValue, header},
};
use serde::Serialize;

#[derive(Serialize)]
pub struct Live {
    status: &'static str,
}

/// Says only that the process can answer. It ignores MiWay, so an outage there
/// never makes the host restart a working server.
pub async fn live() -> ([(HeaderName, HeaderValue); 1], Json<Live>) {
    (
        [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
        Json(Live { status: "ok" }),
    )
}
