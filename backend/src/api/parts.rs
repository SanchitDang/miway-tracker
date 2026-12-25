//! Pieces shared by several responses.

use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::Serialize;

use super::AppState;
use crate::{
    domain::{
        eta::{Estimator, Outlook},
        ids::StopId,
        live::Freshness,
        schedule::{Schedule, Stop, Trip},
    },
    services::live_feed::LiveSnapshot,
};

#[derive(Serialize)]
pub struct StopSummary {
    pub id: StopId,
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

impl From<&Stop> for StopSummary {
    fn from(stop: &Stop) -> Self {
        Self {
            id: stop.id.clone(),
            name: stop.name.clone(),
            latitude: stop.position.0,
            longitude: stop.position.1,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ServiceStatus {
    Scheduled,
    /// Today's last bus has left.
    Ended,
    NoService,
    /// The date is outside the published schedule, so nobody knows yet.
    Unknown,
}

impl ServiceStatus {
    pub fn new(
        schedule: &Schedule,
        stops: &[StopId],
        date: NaiveDate,
        nothing_listed: bool,
    ) -> Self {
        if !nothing_listed {
            Self::Scheduled
        } else if !schedule.data().calendar.covers(date) {
            Self::Unknown
        } else if stops
            .iter()
            .all(|stop| schedule.departures_on(stop, date).is_empty())
        {
            Self::NoService
        } else {
            Self::Ended
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CallStatus {
    Scheduled,
    Predicted,
    /// Expected at any moment, or just leaving.
    Due,
    /// Already left. Listed only when a whole day was asked for.
    Departed,
    Canceled,
}

impl CallStatus {
    pub fn new(outlook: Outlook, now: DateTime<Utc>) -> Self {
        match outlook {
            Outlook::ScheduleOnly => Self::Scheduled,
            Outlook::Estimated(estimate) if estimate.time <= now => Self::Due,
            Outlook::Estimated(_) => Self::Predicted,
            Outlook::Passed => Self::Departed,
            Outlook::Canceled => Self::Canceled,
        }
    }
}

/// The bus now running a trip.
#[derive(Serialize)]
pub struct BusSummary {
    id: String,
    label: Option<String>,
    freshness: Freshness,
}

impl BusSummary {
    pub fn on(estimator: &Estimator<'_>, trip: &Trip, service_date: NaiveDate) -> Option<Self> {
        let report = estimator.bus_on(trip, service_date)?.report;
        let freshness = estimator.limits.check(report.reported_at, estimator.now);
        (freshness != Freshness::Expired).then(|| Self {
            id: report.id.clone(),
            label: report.label.clone(),
            freshness,
        })
    }
}

/// Without live data, the estimator knows only the schedule.
pub fn estimator<'a>(
    state: &AppState,
    schedule: &'a Schedule,
    live: Option<&'a LiveSnapshot>,
    now: DateTime<Utc>,
) -> Estimator<'a> {
    Estimator {
        schedule,
        buses: live.map_or_else(Vec::new, |live| live.buses().collect()),
        predictions: live.map_or(&[], LiveSnapshot::predictions),
        limits: state.freshness,
        now,
    }
}

/// Shows an estimate in the same time zone as the scheduled times.
pub fn local(time: DateTime<Utc>) -> DateTime<Tz> {
    time.with_timezone(&chrono_tz::America::Toronto)
}
