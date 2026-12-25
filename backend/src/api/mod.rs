//! The HTTP layer: routes, handlers and middleware.

mod health;

use axum::{
    Router,
    extract::{MatchedPath, Request},
    http::Method,
    routing::get,
};
use tower_http::{
    cors::CorsLayer,
    trace::{DefaultOnResponse, TraceLayer},
};
use tracing::{Level, Span};

use crate::{config::Config, error::ApiError};

/// Builds the application. `&Config` borrows the settings: the caller keeps
/// ownership, and only the origins needed by CORS are copied.
pub fn router(config: &Config) -> Router {
    let cors = CorsLayer::new()
        .allow_methods([Method::GET])
        .allow_origin(config.allowed_origins.clone());

    Router::new()
        .route("/api/health/live", get(health::live))
        .fallback(async || ApiError::NotFound)
        .method_not_allowed_fallback(async || ApiError::MethodNotAllowed)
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
