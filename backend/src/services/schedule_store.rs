//! Holds the current schedule and keeps it up to date.

use std::{
    io::Cursor,
    sync::{Arc, PoisonError, RwLock},
    time::Duration,
};

use chrono::{DateTime, Utc};
use thiserror::Error;
use tokio::{sync::Notify, time::sleep};

use super::{
    download::DownloadError,
    static_feed_client::{Download, StaticFeedClient},
};
use crate::{
    domain::{
        schedule::{Schedule, ScheduleData, ScheduleError},
        service_time::toronto_date,
    },
    gtfs::static_feed::{self, GtfsError},
};

/// Built into the program, so start-up never depends on MiWay.
const EMBEDDED: &str = include_str!("../../data/route90.json");

const REFRESH_INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
/// The wait after a failure, and the shortest wait before an early check.
const RETRY_INTERVAL: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Error)]
pub enum EmbeddedError {
    #[error("the built-in schedule is not valid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("the built-in schedule is invalid: {0}")]
    Schedule(#[from] ScheduleError),
}

#[derive(Debug, Error)]
pub enum RefreshError {
    #[error(transparent)]
    Download(#[from] DownloadError),
    #[error("the new schedule cannot be read: {0}")]
    Gtfs(#[from] GtfsError),
    #[error("the new schedule is invalid: {0}")]
    Schedule(#[from] ScheduleError),
    #[error("reading the new schedule stopped unexpectedly: {0}")]
    Task(#[from] tokio::task::JoinError),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Refresh {
    Unchanged,
    Updated,
    /// MiWay has published a schedule that does not cover today yet.
    NotCurrentYet,
}

/// `Arc` lets many requests share one schedule without copying it. `RwLock`
/// protects only the pointer, and is held just long enough to copy or swap it.
/// A request that has started keeps the schedule it began with.
pub struct ScheduleStore {
    current: RwLock<Arc<Schedule>>,
    check_requested: Notify,
}

impl ScheduleStore {
    pub fn new(schedule: Schedule) -> Self {
        Self {
            current: RwLock::new(Arc::new(schedule)),
            check_requested: Notify::new(),
        }
    }

    pub fn embedded() -> Result<Self, EmbeddedError> {
        let data: ScheduleData = serde_json::from_str(EMBEDDED)?;
        Ok(Self::new(Schedule::new(data)?))
    }

    pub fn current(&self) -> Arc<Schedule> {
        // A lock is "poisoned" if a thread panicked while holding it. A
        // pointer swap cannot be left half done, so the value is still good.
        Arc::clone(&self.current.read().unwrap_or_else(PoisonError::into_inner))
    }

    /// Asks for an early check, because the live feed mentions something the
    /// schedule doesn't have. Repeated requests count as one.
    pub fn request_check(&self) {
        self.check_requested.notify_one();
    }

    /// Replaces the schedule only after the new one has passed every check.
    /// On any error the current one stays in use.
    pub async fn refresh(
        &self,
        client: &StaticFeedClient,
        now: DateTime<Utc>,
    ) -> Result<Refresh, RefreshError> {
        let current = self.current();
        let Download::New { bytes, etag } = client.download(current.data().etag.as_deref()).await?
        else {
            return Ok(Refresh::Unchanged);
        };

        // Reading 98 MB is steady CPU work with no `.await`, which would block
        // other requests. `spawn_blocking` moves it to a separate thread.
        let new = tokio::task::spawn_blocking(move || {
            let data = static_feed::extract(Cursor::new(bytes), etag)?;
            Ok::<_, RefreshError>(Schedule::new(data)?)
        })
        .await??;

        let today = toronto_date(now);
        if current.data().calendar.covers(today) && !new.data().calendar.covers(today) {
            return Ok(Refresh::NotCurrentYet);
        }
        *self.current.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(new);
        Ok(Refresh::Updated)
    }

    /// Checks at start-up and then every few hours, for as long as the server
    /// runs.
    pub async fn keep_fresh(&self, client: &StaticFeedClient) {
        loop {
            let extra_wait = match self.refresh(client, Utc::now()).await {
                Ok(outcome) => {
                    tracing::info!(?outcome, "checked for a new schedule");
                    REFRESH_INTERVAL - RETRY_INTERVAL
                }
                Err(error) => {
                    tracing::warn!(%error, "kept the current schedule");
                    Duration::ZERO
                }
            };
            sleep(RETRY_INTERVAL).await;
            tokio::select! {
                () = sleep(extra_wait) => {}
                () = self.check_requested.notified() => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::{
        Router,
        http::{HeaderMap, StatusCode, header},
        response::{IntoResponse, Response},
        routing::get,
    };

    use super::*;
    use crate::gtfs::test_feed::TestFeed;

    /// Serves one response from a real local server in place of MiWay.
    async fn client_for(status: StatusCode, body: Vec<u8>) -> StaticFeedClient {
        let handler = async move |headers: HeaderMap| -> Response {
            if headers
                .get(header::IF_NONE_MATCH)
                .is_some_and(|tag| tag == "v2")
            {
                return StatusCode::NOT_MODIFIED.into_response();
            }
            (status, [(header::ETAG, "v2")], body.clone()).into_response()
        };
        let app = Router::new().route("/feed.zip", get(handler));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        StaticFeedClient::new(&format!("http://{address}/feed.zip")).unwrap()
    }

    fn store(etag: &str) -> ScheduleStore {
        let feed = Cursor::new(TestFeed::new().zip());
        let data = static_feed::extract(feed, Some(etag.to_owned())).unwrap();
        ScheduleStore::new(Schedule::new(data).unwrap())
    }

    fn etag(store: &ScheduleStore) -> Option<String> {
        store.current().data().etag.clone()
    }

    fn now() -> DateTime<Utc> {
        "2026-12-24T12:00:00-05:00".parse().unwrap()
    }

    #[test]
    fn the_built_in_schedule_is_valid() {
        ScheduleStore::embedded().unwrap();
    }

    #[tokio::test]
    async fn swaps_in_a_new_schedule_then_reports_it_unchanged() {
        let store = store("v1");
        let client = client_for(StatusCode::OK, TestFeed::new().zip()).await;
        let before = store.current();

        assert_eq!(
            store.refresh(&client, now()).await.unwrap(),
            Refresh::Updated
        );
        assert_eq!(etag(&store).as_deref(), Some("v2"));
        assert_eq!(before.data().etag.as_deref(), Some("v1"));
        assert_eq!(
            store.refresh(&client, now()).await.unwrap(),
            Refresh::Unchanged
        );
    }

    #[tokio::test]
    async fn keeps_the_current_schedule_when_the_new_one_fails() {
        let no_trips = TestFeed::new().with(
            "trips.txt",
            "route_id,service_id,trip_id,trip_headsign,block_id,shape_id\n",
        );
        for (status, body) in [
            (StatusCode::INTERNAL_SERVER_ERROR, Vec::new()),
            (StatusCode::OK, b"<html>Sorry</html>".to_vec()),
            (StatusCode::OK, no_trips.zip()),
        ] {
            let store = store("v1");
            let client = client_for(status, body).await;
            store.refresh(&client, now()).await.unwrap_err();
            assert_eq!(etag(&store).as_deref(), Some("v1"));
        }
    }

    #[tokio::test]
    async fn waits_for_a_schedule_that_has_not_started() {
        let future = TestFeed::new().with(
            "calendar_dates.txt",
            "service_id,date,exception_type\nwk,20270301,1\n",
        );
        let store = store("v1");
        let client = client_for(StatusCode::OK, future.zip()).await;

        assert_eq!(
            store.refresh(&client, now()).await.unwrap(),
            Refresh::NotCurrentYet
        );
        assert_eq!(etag(&store).as_deref(), Some("v1"));

        // Once the current schedule has run out, a newer one is better.
        let later = "2027-02-01T12:00:00-05:00".parse().unwrap();
        assert_eq!(
            store.refresh(&client, later).await.unwrap(),
            Refresh::Updated
        );
    }
}
