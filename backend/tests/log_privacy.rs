//! In its own file, and so its own process, because it captures all logging.

use std::{
    io::{self, Write},
    sync::{Arc, Mutex},
};

use axum::{body::Body, http::Request};
use tower::ServiceExt;
use whereismybus_backend::{
    api::{self, AppState},
    config::Config,
    domain::live::FreshnessLimits,
    services::{live_feed::LiveFeed, schedule_store::ScheduleStore},
};

/// `Arc` shares one buffer between the logger and the test, and `Mutex` allows
/// only one of them to use it at a time.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

const LIMITS: FreshnessLimits = FreshnessLimits {
    live: chrono::Duration::seconds(90),
    stale: chrono::Duration::seconds(300),
};

#[tokio::test]
async fn logs_the_route_but_not_the_requested_url() {
    let captured = Captured::default();
    let writer = captured.clone();
    tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .init();

    let config = Config {
        port: 0,
        allowed_origins: vec![],
        freshness: LIMITS,
    };
    let state = AppState {
        schedules: Arc::new(ScheduleStore::embedded().unwrap()),
        live: Arc::new(LiveFeed::new("http://127.0.0.1:1/", "http://127.0.0.1:1/").unwrap()),
        freshness: LIMITS,
        now: chrono::Utc::now,
    };
    for uri in [
        "/api/v1/stops/secret-stop/departures",
        "/api/health/live?from=secret-stop",
        "/api/v1/journeys?from=secret-stop&to=secret-stop",
        "/api/unknown/secret-stop",
    ] {
        let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
        api::router(&config, state.clone())
            .oneshot(request)
            .await
            .unwrap();
    }

    let logs = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    assert!(logs.contains("/api/health/live"), "{logs}");
    assert!(
        logs.contains("/api/v1/stops/{stop_id}/departures"),
        "{logs}"
    );
    assert!(logs.contains("unmatched"), "{logs}");
    assert!(!logs.contains("secret-stop"), "{logs}");
}
