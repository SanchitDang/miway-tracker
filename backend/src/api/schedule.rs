//! Route, stop and trip endpoints. The response types are separate from the
//! domain types so that internal changes don't alter the public API.

use std::collections::{BTreeMap, BTreeSet};

use axum::extract::{Path, Query, State, rejection::QueryRejection};
use chrono::{DateTime, NaiveDate};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use super::{
    AppState, Cached, cached,
    parts::{BusSummary, CallStatus, ServiceStatus, StopSummary, estimator, local},
};
use crate::{
    domain::{
        eta::{Estimate, Estimator, Moment, Outlook, Source},
        ids::{ShapeId, StopId, TripId},
        journeys::LONGEST_DELAY,
        schedule::{Branch, Point, Trip, Visit},
        service_time::toronto_date,
    },
    error::ApiError,
    services::live_feed::FeedStatus,
};

const DEFAULT_LIMIT: usize = 10;
const MAX_LIMIT: usize = 200;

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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DepartureResponse {
    trip_id: TripId,
    headsign: String,
    branch: Branch,
    /// Differs from the calendar date for a bus running after midnight.
    service_date: NaiveDate,
    scheduled_departure: DateTime<Tz>,
    /// Our best estimate. `None` means that only the schedule is known.
    predicted_departure: Option<DateTime<Tz>>,
    estimate_source: Option<Source>,
    status: CallStatus,
    /// The bus now running this trip, if one is reporting.
    vehicle: Option<BusSummary>,
}

/// A scheduled departure with what the live feeds say about it.
struct Listed<'a> {
    visit: Visit<'a>,
    outlook: Outlook,
}

impl DepartureResponse {
    fn new(listed: &Listed<'_>, estimator: &Estimator<'_>) -> Self {
        let Visit {
            trip, service_date, ..
        } = listed.visit;
        let estimate = match listed.outlook {
            Outlook::Estimated(estimate) => Some(estimate),
            Outlook::ScheduleOnly | Outlook::Passed | Outlook::Canceled => None,
        };
        Self {
            trip_id: trip.id.clone(),
            headsign: trip.headsign.clone(),
            branch: trip.branch,
            service_date,
            scheduled_departure: listed.visit.departure(),
            predicted_departure: estimate.map(|Estimate { time, .. }| local(time)),
            estimate_source: estimate.map(|Estimate { source, .. }| source),
            status: CallStatus::new(listed.outlook, estimator.now),
            vehicle: BusSummary::on(estimator, trip, service_date),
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
    let estimator = estimator(&state, &schedule, live.as_ref(), now);
    let list = |visit| Listed {
        outlook: estimator.outlook(&visit, Moment::Departure),
        visit,
    };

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
                        .is_upcoming(listed.visit.departure().to_utc(), now)
                })
                .collect();
            upcoming
                .sort_by_key(|listed| listed.outlook.expected(listed.visit.departure().to_utc()));
            upcoming
        }
    };

    let body = DeparturesResponse {
        stop: stop.into(),
        date,
        service_status: ServiceStatus::new(
            &schedule,
            std::slice::from_ref(&stop_id),
            date,
            departures.is_empty(),
        ),
        next_service_date: date
            .succ_opt()
            .and_then(|next| schedule.next_departure_date(&stop_id, next)),
        predictions_status: live
            .as_ref()
            .map(|live| live.predictions_status(state.freshness, now)),
        departures: departures
            .iter()
            .take(limit)
            .map(|listed| DepartureResponse::new(listed, &estimator))
            .collect(),
    };
    Ok(cached("no-store", body))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TripResponse {
    id: TripId,
    headsign: String,
    branch: Branch,
    shape_id: Option<ShapeId>,
    service_date: NaiveDate,
    /// What the same bus does before and after this trip.
    previous_trip: Option<BlockTrip>,
    next_trip: Option<BlockTrip>,
    stops: Vec<TripStop>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BlockTrip {
    id: TripId,
    headsign: String,
    branch: Branch,
    scheduled_departure: DateTime<Tz>,
    /// Whether passengers can stay onboard between the two trips. `false`
    /// means that this is not confirmed.
    stay_onboard: bool,
}

impl BlockTrip {
    fn new(trip: &Trip, service_date: NaiveDate, stay_onboard: bool) -> Option<Self> {
        Some(Self {
            id: trip.id.clone(),
            headsign: trip.headsign.clone(),
            branch: trip.branch,
            scheduled_departure: Visit::first(trip, service_date)?.departure(),
            stay_onboard,
        })
    }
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

    let continues = |trip: &Trip, next: &Trip| {
        schedule
            .stay_onboard_for(trip, service_date)
            .is_some_and(|confirmed| confirmed.id == next.id)
    };

    let body = TripResponse {
        id: trip.id.clone(),
        headsign: trip.headsign.clone(),
        branch: trip.branch,
        shape_id: trip.shape_id.clone(),
        service_date,
        previous_trip: schedule
            .previous_in_block(trip, service_date)
            .and_then(|other| BlockTrip::new(other, service_date, continues(other, trip))),
        next_trip: schedule
            .next_in_block(trip, service_date)
            .and_then(|other| BlockTrip::new(other, service_date, continues(trip, other))),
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
