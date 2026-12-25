//! Route, stop and trip endpoints. The response types are separate from the
//! domain types so that internal changes don't alter the public API.

use std::collections::{BTreeMap, BTreeSet};

use axum::extract::{Path, Query, State, rejection::QueryRejection};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use super::{AppState, Cached, cached};
use crate::{
    domain::{
        geometry::straight_line_meters,
        ids::{ShapeId, StopId, TripId},
        live::{Freshness, Outlook},
        schedule::{Branch, Departure, Point, Schedule, Stop},
        service_time::toronto_date,
    },
    error::ApiError,
    services::live_feed::{FeedStatus, LiveSnapshot},
};

const DEFAULT_LIMIT: usize = 10;
const MAX_LIMIT: usize = 200;

/// How close a bus must be to count as standing at a stop.
const AT_STOP_METERS: f64 = 60.0;

/// How late a bus can be and still be listed, if a prediction confirms it.
const LONGEST_DELAY: Duration = Duration::minutes(60);

// `rename_all` gives JavaScript its usual camelCase names.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteResponse {
    short_name: String,
    long_name: String,
    schedule_valid_from: NaiveDate,
    schedule_valid_to: NaiveDate,
    /// Meadowvale Town Centre, where both loops begin.
    terminal_stop_id: Option<StopId>,
    stops: Vec<RouteStop>,
    shapes: Vec<RouteShape>,
}

#[derive(Serialize)]
struct RouteStop {
    #[serde(flatten)]
    stop: StopSummary,
    branches: BTreeSet<Branch>,
}

#[derive(Serialize)]
struct RouteShape {
    id: ShapeId,
    branch: Branch,
    /// Pairs of latitude and longitude, as Leaflet expects.
    points: Vec<Point>,
}

#[derive(Serialize)]
struct StopSummary {
    id: StopId,
    name: String,
    latitude: f64,
    longitude: f64,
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

/// `State` is an extractor: Axum sees the argument's type and passes in the
/// shared state.
pub async fn route(State(state): State<AppState>) -> Cached<RouteResponse> {
    let schedule = state.schedules.current();
    let data = schedule.data();

    let mut stop_branches: BTreeMap<&StopId, BTreeSet<Branch>> = BTreeMap::new();
    let mut shape_branches: BTreeMap<&ShapeId, Branch> = BTreeMap::new();
    for trip in &data.trips {
        for stop_time in &trip.stop_times {
            stop_branches
                .entry(&stop_time.stop_id)
                .or_default()
                .insert(trip.branch);
        }
        if let Some(shape) = &trip.shape_id {
            shape_branches.insert(shape, trip.branch);
        }
    }

    let body = RouteResponse {
        short_name: data.route.short_name.clone(),
        long_name: data.route.long_name.clone(),
        schedule_valid_from: data.calendar.valid_from,
        schedule_valid_to: data.calendar.valid_to,
        terminal_stop_id: schedule.terminal().map(|stop| stop.id.clone()),
        stops: data
            .stops
            .iter()
            .map(|stop| RouteStop {
                stop: stop.into(),
                branches: stop_branches.remove(&stop.id).unwrap_or_default(),
            })
            .collect(),
        shapes: data
            .shapes
            .iter()
            .filter_map(|(id, points)| {
                Some(RouteShape {
                    id: id.clone(),
                    branch: *shape_branches.get(id)?,
                    points: points.clone(),
                })
            })
            .collect(),
    };
    cached("public, max-age=300", body)
}

#[derive(Deserialize)]
pub struct DeparturesQuery {
    date: Option<NaiveDate>,
    limit: Option<usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeparturesResponse {
    stop: StopSummary,
    date: NaiveDate,
    service_status: ServiceStatus,
    /// The first later date with a departure from this stop.
    next_service_date: Option<NaiveDate>,
    /// Whether predictions could be used. `None` for dates other than today.
    predictions_status: Option<FeedStatus>,
    departures: Vec<DepartureResponse>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum ServiceStatus {
    Scheduled,
    /// Today's last bus has left.
    Ended,
    NoService,
    /// The date is outside the published schedule, so nobody knows yet.
    Unknown,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DepartureResponse {
    trip_id: TripId,
    headsign: String,
    branch: Branch,
    /// Differs from the calendar date for a bus running after midnight.
    service_date: NaiveDate,
    scheduled_departure: DateTime<Tz>,
    /// MiWay's estimate. `None` means that only the schedule is known.
    predicted_departure: Option<DateTime<Tz>>,
    status: DepartureStatus,
    /// The bus now running this trip, if one is reporting.
    vehicle: Option<DepartureVehicle>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum DepartureStatus {
    Scheduled,
    Predicted,
    /// Expected at any moment, or just leaving.
    Due,
    /// Already left. Listed only when a whole day was asked for.
    Departed,
    Canceled,
}

#[derive(Serialize)]
struct DepartureVehicle {
    id: String,
    label: Option<String>,
    freshness: Freshness,
}

/// A scheduled departure with what the live feeds say about it.
struct Listed<'a> {
    departure: Departure<'a>,
    outlook: Outlook,
    vehicle: Option<DepartureVehicle>,
}

impl<'a> Listed<'a> {
    fn new(
        departure: Departure<'a>,
        stop: &Stop,
        live: Option<&LiveSnapshot>,
        state: &AppState,
        now: DateTime<Utc>,
    ) -> Self {
        let Some(live) = live else {
            return Self {
                departure,
                outlook: Outlook::ScheduleOnly,
                vehicle: None,
            };
        };
        let report = live
            .vehicles()
            .map(|(report, _)| report)
            .find(|report| report.trip.as_ref().is_some_and(|t| t.is(&departure)));
        let bus_is_here = report.is_some_and(|report| {
            state.freshness.check(report.reported_at, now) == Freshness::Live
                && straight_line_meters(report.position, stop.position) <= AT_STOP_METERS
        });
        let vehicle = report
            .map(|report| DepartureVehicle {
                id: report.id.clone(),
                label: report.label.clone(),
                freshness: state.freshness.check(report.reported_at, now),
            })
            .filter(|vehicle| vehicle.freshness != Freshness::Expired);
        Self {
            outlook: Outlook::new(
                &departure,
                live.predictions(),
                bus_is_here,
                state.freshness,
                now,
            ),
            departure,
            vehicle,
        }
    }

    fn expected(&self) -> DateTime<Utc> {
        match self.outlook {
            Outlook::Predicted(time) => time,
            _ => self.departure.time.to_utc(),
        }
    }
}

impl DepartureResponse {
    fn new(listed: Listed<'_>, now: DateTime<Utc>) -> Self {
        let Listed {
            departure,
            outlook,
            vehicle,
        } = listed;
        let (status, predicted) = match outlook {
            Outlook::ScheduleOnly => (DepartureStatus::Scheduled, None),
            Outlook::Predicted(time) if time <= now => (DepartureStatus::Due, Some(time)),
            Outlook::Predicted(time) => (DepartureStatus::Predicted, Some(time)),
            Outlook::Passed => (DepartureStatus::Departed, None),
            Outlook::Canceled => (DepartureStatus::Canceled, None),
        };
        Self {
            trip_id: departure.trip.id.clone(),
            headsign: departure.trip.headsign.clone(),
            branch: departure.trip.branch,
            service_date: departure.service_date,
            scheduled_departure: departure.time,
            predicted_departure: predicted
                .map(|time| time.with_timezone(&departure.time.timezone())),
            status,
            vehicle,
        }
    }
}

/// Without a date, lists what is still to come today. With one, lists that
/// whole service day.
///
/// Taking the query as a `Result` lets us answer a bad one in our own error
/// format. After that, `?` returns early with an `ApiError`.
pub async fn departures(
    State(state): State<AppState>,
    Path(stop_id): Path<StopId>,
    query: Result<Query<DeparturesQuery>, QueryRejection>,
) -> Result<Cached<DeparturesResponse>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::InvalidDeparturesQuery)?;
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(ApiError::InvalidDeparturesQuery);
    }

    let schedule = state.schedules.current();
    let stop = schedule.stop(&stop_id).ok_or(ApiError::StopNotFound)?;
    let today = toronto_date((state.now)());
    let date = query.date.unwrap_or(today);

    // Live data says nothing about other days. Yesterday counts because its
    // last buses can run past midnight.
    let live = if date == today || Some(date) == today.pred_opt() {
        Some(state.live.snapshot(&schedule).await)
    } else {
        None
    };
    // Read the clock again: the download may have taken a few seconds.
    let now = (state.now)();
    let list = |departure| Listed::new(departure, stop, live.as_ref(), &state, now);

    let departures: Vec<Listed<'_>> = match query.date {
        Some(date) => schedule
            .departures_on(&stop_id, date)
            .into_iter()
            .map(list)
            .collect(),
        None => {
            // Look back so that a late bus is not lost once its scheduled time
            // passes.
            let mut upcoming: Vec<_> = schedule
                .departures_since(&stop_id, now - LONGEST_DELAY, today)
                .into_iter()
                .map(list)
                .filter(|listed| {
                    listed
                        .outlook
                        .is_upcoming(listed.departure.time.to_utc(), now)
                })
                .collect();
            upcoming.sort_by_key(Listed::expected);
            upcoming
        }
    };

    let body = DeparturesResponse {
        stop: stop.into(),
        date,
        service_status: service_status(&schedule, &stop_id, date, departures.is_empty()),
        next_service_date: date
            .succ_opt()
            .and_then(|next| schedule.next_departure_date(&stop_id, next)),
        predictions_status: live
            .as_ref()
            .map(|live| live.predictions_status(state.freshness, now)),
        departures: departures
            .into_iter()
            .take(limit)
            .map(|listed| DepartureResponse::new(listed, now))
            .collect(),
    };
    Ok(cached("no-store", body))
}

fn service_status(
    schedule: &Schedule,
    stop: &StopId,
    date: NaiveDate,
    nothing_listed: bool,
) -> ServiceStatus {
    if !nothing_listed {
        ServiceStatus::Scheduled
    } else if !schedule.data().calendar.covers(date) {
        ServiceStatus::Unknown
    } else if schedule.departures_on(stop, date).is_empty() {
        ServiceStatus::NoService
    } else {
        ServiceStatus::Ended
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TripResponse {
    id: TripId,
    headsign: String,
    branch: Branch,
    shape_id: Option<ShapeId>,
    service_date: NaiveDate,
    stops: Vec<TripStop>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TripStop {
    #[serde(flatten)]
    stop: StopSummary,
    sequence: u32,
    scheduled_arrival: DateTime<Tz>,
    scheduled_departure: DateTime<Tz>,
    can_board: bool,
}

/// A trip runs on many dates, so its times are for today or the next date it
/// runs.
pub async fn trip(
    State(state): State<AppState>,
    Path(trip_id): Path<TripId>,
) -> Result<Cached<TripResponse>, ApiError> {
    let schedule = state.schedules.current();
    let trip = schedule.trip(&trip_id).ok_or(ApiError::TripNotFound)?;
    let service_date = schedule
        .data()
        .calendar
        .first_date([&trip.service_id].into_iter(), toronto_date((state.now)()))
        .ok_or(ApiError::TripNotFound)?;

    let body = TripResponse {
        id: trip.id.clone(),
        headsign: trip.headsign.clone(),
        branch: trip.branch,
        shape_id: trip.shape_id.clone(),
        service_date,
        stops: trip
            .stop_times
            .iter()
            .filter_map(|stop_time| {
                Some(TripStop {
                    stop: schedule.stop(&stop_time.stop_id)?.into(),
                    sequence: stop_time.sequence,
                    scheduled_arrival: stop_time.arrival.on(service_date),
                    scheduled_departure: stop_time.departure.on(service_date),
                    can_board: stop_time.can_board,
                })
            })
            .collect(),
    };
    Ok(cached("no-store", body))
}
