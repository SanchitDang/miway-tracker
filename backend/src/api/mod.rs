//! The HTTP layer: routes, handlers and middleware.

mod health;
mod schedule;

use std::sync::Arc;

use axum::{
    Router,
    extract::{MatchedPath, Request},
    http::Method,
    routing::get,
};
use chrono::{DateTime, Utc};
use tower_http::{
    compression::CompressionLayer,
    cors::CorsLayer,
    trace::{DefaultOnResponse, TraceLayer},
};
use tracing::{Level, Span};

use crate::{config::Config, error::ApiError, services::schedule_store::ScheduleStore};

/// What handlers share. Axum clones it for every request, which is cheap: an
/// `Arc` clone copies a pointer, not the schedule.
#[derive(Clone)]
pub struct AppState {
    pub schedules: Arc<ScheduleStore>,
    /// The clock, as a function so that tests can choose the time.
    pub now: fn() -> DateTime<Utc>,
}

/// Builds the application. `&Config` borrows the settings: the caller keeps
/// ownership, and only the origins needed by CORS are copied.
pub fn router(config: &Config, state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_methods([Method::GET])
        .allow_origin(config.allowed_origins.clone());

    Router::new()
        .route("/api/health/live", get(health::live))
        .route("/api/v1/routes/90", get(schedule::route))
        .route(
            "/api/v1/stops/{stop_id}/departures",
            get(schedule::departures),
        )
        .route("/api/v1/trips/{trip_id}", get(schedule::trip))
        .fallback(async || ApiError::NotFound)
        .method_not_allowed_fallback(async || ApiError::MethodNotAllowed)
        .with_state(state)
        .layer(CompressionLayer::new())
        .layer(cors)
        .layer(
            TraceLayer::new_for_http()
                .make_span_with(request_span)
                .on_response(DefaultOnResponse::new().level(Level::INFO)),
        )
}

/// Logs the route pattern, never the real URL. A URL can contain stop IDs,
/// which could reveal where someone lives.
fn request_span(request: &Request) -> Span {
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched", MatchedPath::as_str);
    tracing::info_span!("request", method = %request.method(), route)
}
