//! Journeys between two places, each given as a set of stops.

use axum::extract::{Query, State, rejection::QueryRejection};
use chrono::{DateTime, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};

use super::{
    AppState, Cached, cached,
    parts::{BusSummary, CallStatus, ServiceStatus, StopSummary, estimator, local},
};
use crate::{
    domain::{
        eta::{Estimator, Outlook, Source},
        ids::{StopId, TripId},
        journeys::{Call, Journey, Onward, Planner, Ride},
        schedule::{Branch, Schedule},
        service_time::toronto_date,
    },
    error::ApiError,
    services::live_feed::FeedStatus,
};

const DEFAULT_LIMIT: usize = 3;
const MAX_LIMIT: usize = 20;
const MAX_STOPS: usize = 6;

#[derive(Deserialize)]
pub struct JourneysQuery {
    /// Stop IDs separated by commas.
    from: String,
    to: String,
    limit: Option<usize>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JourneysResponse {
    date: NaiveDate,
    service_status: ServiceStatus,
    /// The first later date with a bus from any of the `from` stops.
    next_service_date: Option<NaiveDate>,
    predictions_status: FeedStatus,
    journeys: Vec<JourneyResponse>,
    /// Scheduled boarding times of cancelled buses, up to the last journey
    /// listed.
    canceled_departures: Vec<DateTime<Tz>>,
}

#[derive(Serialize)]
struct JourneyResponse {
    transfer: Transfer,
    /// One ride, or two that meet at Meadowvale.
    rides: Vec<RideResponse>,
}

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum Transfer {
    None,
    StayOnboard,
    ChangeBuses,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RideResponse {
    trip_id: TripId,
    headsign: String,
    branch: Branch,
    vehicle: Option<BusSummary>,
    board: CallResponse,
    alight: CallResponse,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct CallResponse {
    stop: StopSummary,
    scheduled_time: DateTime<Tz>,
    estimated_time: Option<DateTime<Tz>>,
    estimate_source: Option<Source>,
    status: CallStatus,
}

pub async fn journeys(
    State(state): State<AppState>,
    query: Result<Query<JourneysQuery>, QueryRejection>,
) -> Result<Cached<JourneysResponse>, ApiError> {
    let Query(query) = query.map_err(|_| ApiError::InvalidJourneysQuery)?;
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(ApiError::InvalidJourneysQuery);
    }
    let schedule = state.schedules.current();
    let mut from = stop_ids(&schedule, &query.from)?;
    let mut to = stop_ids(&schedule, &query.to)?;
    // Buses leave Meadowvale from one stop and arrive at another. To a
    // traveller they are one place.
    if let (Some(start), Some(end)) = (schedule.terminal(), schedule.drop_off()) {
        for stops in [&mut from, &mut to] {
            for (one, other) in [(start, end), (end, start)] {
                if stops.contains(&one.id) && !stops.contains(&other.id) {
                    stops.push(other.id.clone());
                }
            }
        }
    }
    if from.iter().any(|stop| to.contains(stop)) {
        return Err(ApiError::InvalidJourneysQuery);
    }

    let live = state.live.snapshot(&schedule).await;
    let now = (state.now)();
    let today = toronto_date(now);
    let estimator = estimator(&state, &schedule, Some(&live), now);
    let planner = Planner {
        estimator: &estimator,
        from: &from,
        to: &to,
    };
    // Yesterday's last buses can run past midnight.
    let mut plan = planner.plan(today.pred_opt().into_iter().chain([today]));
    // Near the end of the day only cancelled buses may be left, so show them.
    let listed_until = plan
        .journeys
        .get(limit - 1)
        .map(|journey| journey.first.board.scheduled);
    plan.journeys.truncate(limit);

    let body = JourneysResponse {
        date: today,
        service_status: ServiceStatus::new(&schedule, &from, today, plan.journeys.is_empty()),
        next_service_date: today.succ_opt().and_then(|tomorrow| {
            from.iter()
                .filter_map(|stop| schedule.next_departure_date(stop, tomorrow))
                .min()
        }),
        predictions_status: live.predictions_status(state.freshness, now),
        canceled_departures: plan
            .canceled
            .iter()
            .map(|call| call.scheduled)
            .filter(|time| listed_until.is_none_or(|until| *time <= until))
            .map(local)
            .collect(),
        journeys: plan
            .journeys
            .iter()
            .map(|journey| describe(&estimator, journey))
            .collect::<Option<_>>()
            .unwrap_or_default(),
    };
    Ok(cached("no-store", body))
}

fn stop_ids(schedule: &Schedule, text: &str) -> Result<Vec<StopId>, ApiError> {
    let ids: Vec<StopId> = text.split(',').map(StopId::from).collect();
    if ids.len() > MAX_STOPS || text.is_empty() {
        return Err(ApiError::InvalidJourneysQuery);
    }
    if ids.iter().any(|id| schedule.stop(id).is_none()) {
        return Err(ApiError::StopNotFound);
    }
    Ok(ids)
}

fn describe(estimator: &Estimator<'_>, journey: &Journey<'_>) -> Option<JourneyResponse> {
    let first = describe_ride(estimator, &journey.first)?;
    let (transfer, second) = match &journey.onward {
        Onward::None => (Transfer::None, None),
        Onward::StayOnboard(ride) => (Transfer::StayOnboard, Some(ride)),
        Onward::ChangeBuses(ride) => (Transfer::ChangeBuses, Some(ride)),
    };
    let mut rides = vec![first];
    if let Some(ride) = second {
        rides.push(describe_ride(estimator, ride)?);
    }
    Some(JourneyResponse { transfer, rides })
}

fn describe_ride(estimator: &Estimator<'_>, ride: &Ride<'_>) -> Option<RideResponse> {
    let visit = &ride.board.visit;
    Some(RideResponse {
        trip_id: visit.trip.id.clone(),
        headsign: visit.trip.headsign.clone(),
        branch: visit.trip.branch,
        vehicle: BusSummary::on(estimator, visit.trip, visit.service_date),
        board: describe_call(estimator.schedule, &ride.board, estimator.now)?,
        alight: describe_call(estimator.schedule, &ride.alight, estimator.now)?,
    })
}

fn describe_call(schedule: &Schedule, call: &Call<'_>, now: DateTime<Utc>) -> Option<CallResponse> {
    let estimate = match call.outlook {
        Outlook::Estimated(estimate) => Some(estimate),
        Outlook::ScheduleOnly | Outlook::Passed | Outlook::Canceled => None,
    };
    Some(CallResponse {
        stop: schedule.stop(&call.visit.stop_time.stop_id)?.into(),
        scheduled_time: local(call.scheduled),
        estimated_time: estimate.map(|estimate| local(estimate.time)),
        estimate_source: estimate.map(|estimate| estimate.source),
        status: CallStatus::new(call.outlook, now),
    })
}
