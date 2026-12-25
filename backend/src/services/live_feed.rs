//! Fetches MiWay's live feeds and shares the result between all users.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use reqwest::Client;
use thiserror::Error;
use tokio::sync::Mutex;

use super::download::{self, DownloadError};
use crate::{
    domain::{
        live::{
            Bus, Freshness, FreshnessLimits, Motion, MotionTracker, TripPrediction, VehicleReport,
        },
        progress::ProgressTracker,
        schedule::Schedule,
    },
    gtfs::realtime::{self, Decoded, RealtimeError},
};

pub const MIWAY_VEHICLES_URL: &str = "https://www.miapp.ca/GTFS_RT/Vehicle/VehiclePositions.pb";
pub const MIWAY_PREDICTIONS_URL: &str = "https://www.miapp.ca/GTFS_RT/TripUpdate/TripUpdates.pb";

/// MiWay publishes about every 15 seconds, so asking more often is wasteful.
const CACHE_TIME: Duration = Duration::from_secs(10);

/// The larger feed is about 0.3 MB.
const MAX_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, Error)]
enum FetchError {
    #[error(transparent)]
    Download(#[from] DownloadError),
    #[error(transparent)]
    Decode(#[from] RealtimeError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedStatus {
    Ok,
    /// The data is a little old, or the last download failed.
    Delayed,
    /// There is no data recent enough to use.
    Unavailable,
}

/// The last good copy of one feed.
#[derive(Debug, Clone)]
struct Feed<T> {
    data: Option<Arc<Decoded<T>>>,
    last_fetch_failed: bool,
}

impl<T> Feed<T> {
    const EMPTY: Self = Self {
        data: None,
        last_fetch_failed: false,
    };

    /// A failure keeps the previous copy. Its age then shows that it is old.
    fn store(&mut self, name: &str, result: Result<Decoded<T>, FetchError>) {
        self.last_fetch_failed = result.is_err();
        match result {
            Ok(data) => self.data = Some(Arc::new(data)),
            Err(error) => tracing::warn!(feed = name, %error, "live feed failed"),
        }
    }

    fn status(&self, limits: FreshnessLimits, now: DateTime<Utc>) -> FeedStatus {
        match limits.check(self.published_at(), now) {
            Freshness::Live if !self.last_fetch_failed => FeedStatus::Ok,
            Freshness::Live | Freshness::Stale => FeedStatus::Delayed,
            Freshness::Expired | Freshness::Unknown => FeedStatus::Unavailable,
        }
    }

    fn published_at(&self) -> Option<DateTime<Utc>> {
        self.data.as_ref().map(|data| data.published_at)
    }

    fn items(&self) -> &[T] {
        self.data.as_ref().map_or(&[], |data| &data.items)
    }
}

/// Both feeds at one moment. Cloning copies two pointers and two short lists.
#[derive(Debug, Clone)]
pub struct LiveSnapshot {
    vehicles: Feed<VehicleReport>,
    // One entry for each vehicle, in the same order.
    motions: Vec<Motion>,
    progress: Vec<Option<f64>>,
    predictions: Feed<TripPrediction>,
}

impl LiveSnapshot {
    pub fn buses(&self) -> impl Iterator<Item = Bus<'_>> {
        self.vehicles
            .items()
            .iter()
            .zip(&self.motions)
            .zip(&self.progress)
            .map(|((report, &motion), &progress)| Bus {
                report,
                motion,
                progress,
            })
    }

    pub fn predictions(&self) -> &[TripPrediction] {
        self.predictions.items()
    }

    pub fn vehicles_published_at(&self) -> Option<DateTime<Utc>> {
        self.vehicles.published_at()
    }

    pub fn vehicles_status(&self, limits: FreshnessLimits, now: DateTime<Utc>) -> FeedStatus {
        self.vehicles.status(limits, now)
    }

    pub fn predictions_status(&self, limits: FreshnessLimits, now: DateTime<Utc>) -> FeedStatus {
        self.predictions.status(limits, now)
    }
}

struct Cache {
    checked_at: Option<Instant>,
    motion: MotionTracker,
    progress: ProgressTracker,
    snapshot: LiveSnapshot,
}

pub struct LiveFeed {
    http: Client,
    vehicles_url: String,
    predictions_url: String,
    cache: Mutex<Cache>,
}

impl LiveFeed {
    pub fn new(vehicles_url: &str, predictions_url: &str) -> Result<Self, DownloadError> {
        Ok(Self {
            http: download::client(Duration::from_secs(8))?,
            vehicles_url: vehicles_url.to_owned(),
            predictions_url: predictions_url.to_owned(),
            cache: Mutex::new(Cache {
                checked_at: None,
                motion: MotionTracker::default(),
                progress: ProgressTracker::default(),
                snapshot: LiveSnapshot {
                    vehicles: Feed::EMPTY,
                    motions: Vec::new(),
                    progress: Vec::new(),
                    predictions: Feed::EMPTY,
                },
            }),
        })
    }

    /// Returns recent data, downloading it only if nobody has in the last few
    /// seconds.
    ///
    /// The lock is held during the download on purpose. Requests that arrive
    /// meanwhile wait, then find the fresh copy, so MiWay sees one download
    /// however many people are using the app. This needs Tokio's `Mutex`, which
    /// may be held across an `.await`; the standard one must not be.
    pub async fn snapshot(&self, schedule: &Schedule) -> LiveSnapshot {
        let mut cache = self.cache.lock().await;
        if cache
            .checked_at
            .is_some_and(|time| time.elapsed() < CACHE_TIME)
        {
            return cache.snapshot.clone();
        }

        let wanted = |route: Option<&str>, trip: Option<&str>| {
            route == Some(schedule.data().route.id.as_str())
                || trip.is_some_and(|trip| schedule.trip(&trip.into()).is_some())
        };
        let vehicles = async {
            let bytes = download::get(&self.http, &self.vehicles_url, MAX_BYTES).await?;
            Ok(realtime::decode_vehicles(&bytes, wanted)?)
        };
        let predictions = async {
            let bytes = download::get(&self.http, &self.predictions_url, MAX_BYTES).await?;
            Ok(realtime::decode_predictions(&bytes, wanted)?)
        };
        // Runs both at once, like `Promise.allSettled`.
        let (vehicles, predictions) = tokio::join!(vehicles, predictions);

        // Splits the guard into separate borrows of each field.
        let Cache {
            checked_at,
            motion,
            progress,
            snapshot,
        } = &mut *cache;
        if let Ok(vehicles) = &vehicles {
            snapshot.motions = motion.update(&vehicles.items);
            snapshot.progress = progress.update(schedule, &vehicles.items);
        }
        snapshot.vehicles.store("vehicles", vehicles);
        snapshot.predictions.store("predictions", predictions);
        // Failures count too, so an outage doesn't cause a flood of retries.
        *checked_at = Some(Instant::now());
        snapshot.clone()
    }
}
