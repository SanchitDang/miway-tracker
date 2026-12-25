//! Live Route 90 buses.

use axum::extract::State;
use chrono::{DateTime, Utc};
use chrono_tz::Tz;
use serde::Serialize;

use super::{
    AppState, Cached, cached,
    parts::{estimator, local},
};
use crate::{
    domain::{
        eta::{Estimator, Moment, Outlook},
        geometry::straight_line_meters,
        ids::{StopId, TripId},
        live::{Bus, Freshness, Motion, VehicleReport},
        schedule::{Branch, Stop, Visit},
    },
    error::ApiError,
    services::live_feed::FeedStatus,
};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct VehiclesResponse {
    feed_status: FeedStatus,
    feed_published_at: Option<DateTime<Utc>>,
    /// Lets the app age positions itself while it is offline.
    stale_after_seconds: i64,
    expires_after_seconds: i64,
    /// Buses left out because their last report is too old.
    expired_count: usize,
    vehicles: Vec<VehicleResponse>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VehicleResponse {
    id: String,
    /// The bus number.
    label: Option<String>,
    trip_id: Option<TripId>,
    /// `None` when the trip is not in our schedule.
    headsign: Option<String>,
    branch: Branch,
    latitude: f64,
    longitude: f64,
    bearing: Option<f32>,
    speed_kmh: Option<i32>,
    motion: Motion,
    freshness: Freshness,
    reported_at: Option<DateTime<Utc>>,
    age_seconds: Option<i64>,
    nearest_stop: Option<NearestStop>,
    /// In a straight line, not the distance left to drive.
    straight_line_meters_to_meadowvale: Option<i64>,
    /// Left to drive along the route. `None` if the bus's place on it is not
    /// known for sure.
    route_meters_to_meadowvale: Option<i64>,
    /// When the bus ends its loop.
    meadowvale_arrival: Option<Arrival>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Arrival {
    scheduled_time: DateTime<Tz>,
    estimated_time: Option<DateTime<Tz>>,
}

#[derive(Serialize)]
struct NearestStop {
    id: StopId,
    name: String,
    meters: i64,
}

pub async fn vehicles(State(state): State<AppState>) -> Result<Cached<VehiclesResponse>, ApiError> {
    let schedule = state.schedules.current();
    let snapshot = state.live.snapshot(&schedule).await;
    let now = (state.now)();

    let feed_status = snapshot.vehicles_status(state.freshness, now);
    if feed_status == FeedStatus::Unavailable {
        return Err(ApiError::LiveUnavailable);
    }

    let estimator = estimator(&state, &schedule, Some(&snapshot), now);
    let mut expired_count = 0;
    let mut vehicles = Vec::new();
    for bus in &estimator.buses {
        // A trip we don't know suggests that MiWay has a newer schedule.
        if let Some(trip) = &bus.report.trip
            && schedule.trip(&trip.trip_id).is_none()
        {
            state.schedules.request_check();
        }
        match state.freshness.check(bus.report.reported_at, now) {
            Freshness::Expired => expired_count += 1,
            freshness => vehicles.push(describe(&estimator, bus, freshness)),
        }
    }

    let body = VehiclesResponse {
        feed_status,
        feed_published_at: snapshot.vehicles_published_at(),
        stale_after_seconds: state.freshness.live.num_seconds(),
        expires_after_seconds: state.freshness.stale.num_seconds(),
        expired_count,
        vehicles,
    };
    Ok(cached("no-store", body))
}

fn describe(estimator: &Estimator<'_>, bus: &Bus<'_>, freshness: Freshness) -> VehicleResponse {
    let Estimator { schedule, now, .. } = *estimator;
    let Bus { report, motion, .. } = *bus;
    let trip = report
        .trip
        .as_ref()
        .and_then(|trip| schedule.trip(&trip.trip_id));
    // Prefer the bus's own stops: another variant's stop may be closer.
    let nearest_stop = match trip {
        Some(trip) => nearest(
            report,
            trip.stop_times
                .iter()
                .filter_map(|stop_time| schedule.stop(&stop_time.stop_id)),
        ),
        None => nearest(report, schedule.data().stops.iter()),
    };
    // What an old report says about movement is no longer true.
    let is_live = freshness == Freshness::Live;

    VehicleResponse {
        id: report.id.clone(),
        label: report.label.clone(),
        trip_id: report.trip.as_ref().map(|trip| trip.trip_id.clone()),
        headsign: trip.map(|trip| trip.headsign.clone()),
        branch: trip.map_or(Branch::Other, |trip| trip.branch),
        latitude: report.position.0,
        longitude: report.position.1,
        bearing: report.bearing,
        speed_kmh: report
            .speed
            .filter(|_| is_live)
            .map(|speed| (speed * 3.6).round() as i32),
        motion: if is_live { motion } else { Motion::Unknown },
        freshness,
        reported_at: report.reported_at,
        age_seconds: report
            .reported_at
            .filter(|_| freshness != Freshness::Unknown)
            .map(|time| (now - time).num_seconds().max(0)),
        nearest_stop,
        straight_line_meters_to_meadowvale: schedule
            .terminal()
            .map(|stop| straight_line_meters(report.position, stop.position).round() as i64),
        route_meters_to_meadowvale: trip.filter(|_| is_live).and_then(|trip| {
            let end = schedule.layout(&trip.id)?.stops.last()?;
            Some((end - bus.progress?).max(0.0).round() as i64)
        }),
        meadowvale_arrival: trip.and_then(|trip| {
            let service_date = report.trip.as_ref()?.service_date?;
            let end = Visit::last(trip, service_date)?;
            Some(Arrival {
                scheduled_time: end.arrival(),
                estimated_time: match estimator.outlook(&end, Moment::Arrival) {
                    Outlook::Estimated(estimate) => Some(local(estimate.time)),
                    Outlook::ScheduleOnly | Outlook::Passed | Outlook::Canceled => None,
                },
            })
        }),
    }
}

fn nearest<'a>(
    report: &VehicleReport,
    stops: impl Iterator<Item = &'a Stop>,
) -> Option<NearestStop> {
    stops
        .map(|stop| (straight_line_meters(report.position, stop.position), stop))
        // Decimals have no full ordering because of NaN; `total_cmp` has one.
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(meters, stop)| NearestStop {
            id: stop.id.clone(),
            name: stop.name.clone(),
            meters: meters.round() as i64,
        })
}
