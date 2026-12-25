use axum::{extract::State, http::StatusCode};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;

use super::{AppState, Cached, cached};
use crate::{domain::service_time::toronto_date, services::live_feed::FeedStatus};

#[derive(Serialize)]
pub struct Live {
    status: &'static str,
}

/// Says only that the process can answer. It ignores MiWay, so an outage there
/// never makes the host restart a working server.
pub async fn live() -> Cached<Live> {
    cached("no-store", Live { status: "ok" })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    status: &'static str,
    schedule_covers_today: bool,
    schedule_valid_to: NaiveDate,
    /// Whether a Route 90 bus should be on the road now.
    in_service: bool,
    vehicles_feed: FeedStatus,
    predictions_feed: FeedStatus,
    feed_published_at: Option<DateTime<Utc>>,
}

/// Tells the uptime monitor whether the app is useful right now. A 503 raises
/// an alert.
///
/// Live feeds count only while buses should be running, so quiet nights and
/// holidays raise no false alarms.
pub async fn full(State(state): State<AppState>) -> (StatusCode, Cached<Health>) {
    let schedule = state.schedules.current();
    let snapshot = state.live.snapshot(&schedule).await;
    let now = (state.now)();

    let schedule_covers_today = schedule.data().calendar.covers(toronto_date(now));
    let in_service = schedule.in_service(now);
    let vehicles_feed = snapshot.vehicles_status(state.freshness, now);
    let predictions_feed = snapshot.predictions_status(state.freshness, now);
    let live_fault =
        in_service && [vehicles_feed, predictions_feed].contains(&FeedStatus::Unavailable);
    let healthy = schedule_covers_today && !live_fault;

    let (code, status) = if healthy {
        (StatusCode::OK, "ok")
    } else {
        (StatusCode::SERVICE_UNAVAILABLE, "degraded")
    };
    let body = Health {
        status,
        schedule_covers_today,
        schedule_valid_to: schedule.data().calendar.valid_to,
        in_service,
        vehicles_feed,
        predictions_feed,
        feed_published_at: snapshot.vehicles_published_at(),
    };
    (code, cached("no-store", body))
}
