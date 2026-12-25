//! The HTTP layer: routes, handlers and middleware.

mod health;
mod journeys;
mod parts;
mod schedule;
mod vehicles;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{MatchedPath, Request},
    http::{HeaderName, HeaderValue, Method, header},
    routing::get,
};
use chrono::{DateTime, Utc};
use tower_http::{
    compression::CompressionLayer,
    cors::CorsLayer,
    trace::{DefaultOnResponse, TraceLayer},
};
use tracing::{Level, Span};

use crate::{
    config::Config,
    domain::live::FreshnessLimits,
    error::ApiError,
    services::{live_feed::LiveFeed, schedule_store::ScheduleStore},
};

/// What handlers share. Axum clones it for every request, which is cheap: an
/// `Arc` clone copies a pointer, not the schedule.
#[derive(Clone)]
pub struct AppState {
    pub schedules: Arc<ScheduleStore>,
    pub live: Arc<LiveFeed>,
    pub freshness: FreshnessLimits,
    /// The clock, as a function so that tests can choose the time.
    pub now: fn() -> DateTime<Utc>,
}

/// A JSON body with its `Cache-Control` header.
type Cached<T> = ([(HeaderName, HeaderValue); 1], Json<T>);

fn cached<T>(policy: &'static str, body: T) -> Cached<T> {
    (
        [(header::CACHE_CONTROL, HeaderValue::from_static(policy))],
        Json(body),
    )
}

/// Builds the application. `&Config` borrows the settings: the caller keeps
/// ownership, and only the origins needed by CORS are copied.
pub fn router(config: &Config, state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_methods([Method::GET])
        .allow_origin(config.allowed_origins.clone());

    Router::new()
        .route("/api/health/live", get(health::live))
        .route("/api/health", get(health::full))
        .route("/api/v1/routes/90", get(schedule::route))
        .route("/api/v1/routes/90/vehicles", get(vehicles::vehicles))
        .route(
            "/api/v1/stops/{stop_id}/departures",
            get(schedule::departures),
        )
        .route("/api/v1/journeys", get(journeys::journeys))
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
