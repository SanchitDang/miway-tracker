//! Sends requests through the real router, without opening a network port.
//! The schedule is a small invented one, so new MiWay data can't break these.

use std::sync::Arc;

use axum::{
    body::{Body, to_bytes},
    http::{HeaderValue, Request, Response, StatusCode, header},
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use tower::ServiceExt;
use whereismybus_backend::{
    api::{self, AppState},
    config::Config,
    domain::{live::FreshnessLimits, schedule::Schedule},
    services::{live_feed::LiveFeed, schedule_store::ScheduleStore},
};

const LIMITS: FreshnessLimits = FreshnessLimits {
    live: chrono::Duration::seconds(90),
    stale: chrono::Duration::seconds(300),
};

const FRONTEND: &str = "https://frontend.example";

/// Thursday 24 December at noon in Toronto.
fn thursday_noon() -> DateTime<Utc> {
    "2026-12-24T17:00:00Z".parse().unwrap()
}

/// Friday 25 December, a holiday.
fn holiday() -> DateTime<Utc> {
    "2026-12-25T17:00:00Z".parse().unwrap()
}

fn thursday_night() -> DateTime<Utc> {
    "2026-12-25T04:30:00Z".parse().unwrap()
}

/// Weekday service on 24 and 28 December. The schedule ends on the 31st.
fn schedule() -> Schedule {
    let stop =
        |id: &str| json!({ "id": id, "name": format!("Stop {id}"), "position": [43.5, -79.7] });
    // Times are in seconds: 7:00, 13:00 and 13:20 from the start. One
    // bus runs the last two.
    let trip = |id: &str, headsign: &str, branch: &str, start: u32| {
        let call = |stop: &str, sequence: u32, can_board: bool| {
            let time = start + sequence * 600;
            json!({ "stop_id": stop, "sequence": sequence, "arrival": time,
                    "departure": time, "can_board": can_board })
        };
        json!({
            "id": id, "service_id": "wk", "headsign": headsign, "branch": branch,
            "block_id": if id == "t1" { "b1" } else { "b2" }, "shape_id": "s1",
            "stop_times": [call("A", 0, true), call("B", 1, true), call("C", 2, false)]
        })
    };
    let mut data = json!({
        "etag": null,
        "route": { "id": "90", "short_name": "90", "long_name": "Loop" },
        "calendar": {
            "valid_from": "2026-12-21", "valid_to": "2026-12-31",
            "services": { "wk": ["2026-12-24", "2026-12-28"] }
        },
        "stops": [stop("A"), stop("B"), stop("C"), stop("E")],
        "shapes": { "s1": [[43.5, -79.7], [43.6, -79.8]] },
        "trips": [
            trip("t1", "90 W Terragar", "terragar", 25_200),
            trip("t2", "90 W Terragar", "terragar", 46_800),
            trip("t3", "90 E Copenhagen", "copenhagen", 48_000),
        ]
    });
    // The Copenhagen branch has its own stop.
    data["trips"][2]["stop_times"][1]["stop_id"] = json!("E");
    Schedule::new(serde_json::from_value(data).unwrap()).unwrap()
}

async fn send(method: &str, path: &str, origin: &str) -> Response<Body> {
    send_at(thursday_noon, method, path, origin).await
}

async fn get_json(now: fn() -> DateTime<Utc>, path: &str) -> Value {
    let response = send_at(now, "GET", path, FRONTEND).await;
    assert_eq!(response.status(), StatusCode::OK, "{path}");
    json_body(response).await
}

async fn send_at(
    now: fn() -> DateTime<Utc>,
    method: &str,
    path: &str,
    origin: &str,
) -> Response<Body> {
    let state = AppState {
        schedules: Arc::new(ScheduleStore::new(schedule())),
        // Nothing listens here, so these tests also cover a MiWay outage.
        live: Arc::new(LiveFeed::new("http://127.0.0.1:1/", "http://127.0.0.1:1/").unwrap()),
        freshness: LIMITS,
        now,
    };
    let config = Config {
        port: 0,
        allowed_origins: vec![HeaderValue::from_static(FRONTEND)],
        freshness: LIMITS,
    };
    let request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::ORIGIN, origin)
        .body(Body::empty())
        .unwrap();
    api::router(&config, state).oneshot(request).await.unwrap()
}

async fn json_body(response: Response<Body>) -> Value {
    let bytes = to_bytes(response.into_body(), 64 * 1024).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn live_reports_ok_and_is_never_cached() {
    let response = send("GET", "/api/health/live", FRONTEND).await;
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
    assert_eq!(json_body(response).await, json!({ "status": "ok" }));
}

#[tokio::test]
async fn unknown_address_uses_the_shared_error_format() {
    let response = send("GET", "/api/nope", FRONTEND).await;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);
    assert_eq!(
        json_body(response).await,
        json!({ "error": {
            "code": "NOT_FOUND",
            "message": "This address does not exist.",
            "retryable": false
        }})
    );
}

#[tokio::test]
async fn wrong_method_uses_the_shared_error_format() {
    let response = send("POST", "/api/health/live", FRONTEND).await;
    assert_eq!(response.status(), StatusCode::METHOD_NOT_ALLOWED);
    assert_eq!(
        json_body(response).await["error"]["code"],
        "METHOD_NOT_ALLOWED"
    );
}

#[tokio::test]
async fn only_configured_origins_are_allowed() {
    let allowed = send("GET", "/api/health/live", FRONTEND).await;
    assert_eq!(
        allowed.headers()[header::ACCESS_CONTROL_ALLOW_ORIGIN],
        FRONTEND
    );

    let other = send("GET", "/api/health/live", "https://other.example").await;
    assert!(
        !other
            .headers()
            .contains_key(header::ACCESS_CONTROL_ALLOW_ORIGIN)
    );
}

#[tokio::test]
async fn route_lists_stops_and_shapes_by_branch() {
    let body = get_json(thursday_noon, "/api/v1/routes/90").await;
    assert_eq!(body["shortName"], "90");
    assert_eq!(body["scheduleValidTo"], "2026-12-31");
    assert_eq!(body["terminalStopId"], "A");
    assert_eq!(
        body["stops"][0],
        json!({ "id": "A", "name": "Stop A", "latitude": 43.5, "longitude": -79.7,
                "branches": ["terragar", "copenhagen"] })
    );
    assert_eq!(body["shapes"][0]["points"][1], json!([43.6, -79.8]));
}

#[tokio::test]
async fn departures_default_to_what_is_still_to_come_today() {
    let body = get_json(thursday_noon, "/api/v1/stops/A/departures").await;
    assert_eq!(body["serviceStatus"], "scheduled");
    assert_eq!(body["nextServiceDate"], "2026-12-28");
    assert_eq!(body["predictionsStatus"], "unavailable");
    assert_eq!(body["departures"].as_array().unwrap().len(), 2);
    assert_eq!(
        body["departures"][0],
        json!({ "tripId": "t2", "headsign": "90 W Terragar", "branch": "terragar",
                "serviceDate": "2026-12-24",
                "scheduledDeparture": "2026-12-24T13:00:00-05:00",
                "predictedDeparture": null, "estimateSource": null,
                "status": "scheduled", "vehicle": null })
    );
}

#[tokio::test]
async fn departures_accept_a_date_and_a_limit() {
    let path = "/api/v1/stops/A/departures?date=2026-12-28&limit=1";
    let body = get_json(thursday_noon, path).await;
    assert_eq!(body["departures"].as_array().unwrap().len(), 1);
    assert_eq!(
        body["departures"][0]["scheduledDeparture"],
        "2026-12-28T07:00:00-05:00"
    );
    assert_eq!(body["nextServiceDate"], Value::Null);
}

#[tokio::test]
async fn departures_explain_why_there_are_none() {
    let stop = "/api/v1/stops/A/departures";
    let unknown = format!("{stop}?date=2027-06-01");
    for (now, path, status, next) in [
        (
            holiday as fn() -> _,
            stop,
            "no_service",
            json!("2026-12-28"),
        ),
        (thursday_night, stop, "ended", json!("2026-12-28")),
        (holiday, unknown.as_str(), "unknown", Value::Null),
    ] {
        let body = get_json(now, path).await;
        assert_eq!(body["serviceStatus"], status, "{path}");
        assert_eq!(body["nextServiceDate"], next, "{path}");
        assert_eq!(body["departures"], json!([]), "{path}");
    }
}

#[tokio::test]
async fn a_trip_shows_its_times_on_the_next_date_it_runs() {
    let body = get_json(holiday, "/api/v1/trips/t1").await;
    assert_eq!(body["serviceDate"], "2026-12-28");
    assert_eq!(body["shapeId"], "s1");
    assert_eq!(body["stops"][1]["id"], "B");
    assert_eq!(
        body["stops"][1]["scheduledArrival"],
        "2026-12-28T07:10:00-05:00"
    );
    assert_eq!(body["stops"][2]["canBoard"], false);
}

#[tokio::test]
async fn a_trip_names_the_same_buses_other_trips() {
    let body = get_json(thursday_noon, "/api/v1/trips/t2").await;
    assert_eq!(body["previousTrip"], Value::Null);
    assert_eq!(
        body["nextTrip"],
        json!({ "id": "t3", "headsign": "90 E Copenhagen", "branch": "copenhagen",
                "scheduledDeparture": "2026-12-24T13:20:00-05:00", "stayOnboard": true })
    );
    let body = get_json(thursday_noon, "/api/v1/trips/t3").await;
    assert_eq!(body["previousTrip"]["id"], "t2");
    assert_eq!(body["previousTrip"]["stayOnboard"], true);
    assert_eq!(body["nextTrip"], Value::Null);
}

#[tokio::test]
async fn journeys_stay_onboard_at_meadowvale() {
    let body = get_json(thursday_noon, "/api/v1/journeys?from=B&to=E").await;
    assert_eq!(body["serviceStatus"], "scheduled");
    assert_eq!(body["predictionsStatus"], "unavailable");
    assert_eq!(body["canceledDepartures"], json!([]));
    let [journey] = &body["journeys"].as_array().unwrap()[..] else {
        panic!("{body}");
    };
    assert_eq!(journey["transfer"], "stay_onboard");
    let calls: Vec<_> = journey["rides"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|ride| [&ride["board"], &ride["alight"]])
        .map(|call| json!([call["stop"]["id"], call["scheduledTime"], call["status"]]))
        .collect();
    assert_eq!(
        calls,
        [
            json!(["B", "2026-12-24T13:10:00-05:00", "scheduled"]),
            json!(["C", "2026-12-24T13:20:00-05:00", "scheduled"]),
            json!(["A", "2026-12-24T13:20:00-05:00", "scheduled"]),
            json!(["E", "2026-12-24T13:30:00-05:00", "scheduled"]),
        ]
    );
}

#[tokio::test]
async fn journeys_treat_meadowvale_as_one_place() {
    // A is where buses leave, and C is where they arrive.
    for path in ["from=B&to=A", "from=C&to=B"] {
        let body = get_json(thursday_noon, &format!("/api/v1/journeys?{path}")).await;
        assert_eq!(body["journeys"][0]["transfer"], "none", "{path}");
    }
}

#[tokio::test]
async fn journeys_explain_why_there_are_none() {
    for (now, status) in [
        (holiday as fn() -> _, "no_service"),
        (thursday_night, "ended"),
    ] {
        let body = get_json(now, "/api/v1/journeys?from=B&to=E").await;
        assert_eq!(body["serviceStatus"], status);
        assert_eq!(body["nextServiceDate"], "2026-12-28");
        assert_eq!(body["journeys"], json!([]));
    }
}

#[tokio::test]
async fn bad_requests_get_a_clear_error() {
    let stop = "/api/v1/stops/A/departures";
    for (path, status, code) in [
        ("/api/v1/stops/nope/departures", 404, "STOP_NOT_FOUND"),
        ("/api/v1/trips/nope", 404, "TRIP_NOT_FOUND"),
        (&format!("{stop}?date=tomorrow"), 400, "INVALID_QUERY"),
        (&format!("{stop}?limit=0"), 400, "INVALID_QUERY"),
        (&format!("{stop}?limit=201"), 400, "INVALID_QUERY"),
        (&format!("{stop}?limit=-1"), 400, "INVALID_QUERY"),
        ("/api/v1/journeys", 400, "INVALID_QUERY"),
        ("/api/v1/journeys?from=&to=E", 400, "INVALID_QUERY"),
        ("/api/v1/journeys?from=B&to=B,E", 400, "INVALID_QUERY"),
        ("/api/v1/journeys?from=A&to=C", 400, "INVALID_QUERY"),
        (
            "/api/v1/journeys?from=B&to=E,E,E,E,E,E,E",
            400,
            "INVALID_QUERY",
        ),
        ("/api/v1/journeys?from=B&to=nope", 404, "STOP_NOT_FOUND"),
    ] {
        let response = send("GET", path, FRONTEND).await;
        assert_eq!(response.status(), status, "{path}");
        assert_eq!(json_body(response).await["error"]["code"], code, "{path}");
    }
}

/// These tests have no live feed, which matters only while buses run.
#[tokio::test]
async fn health_ignores_the_live_feed_outside_service_hours() {
    let response = send_at(holiday, "GET", "/api/health", FRONTEND).await;
    assert_eq!(response.status(), StatusCode::OK);
    let body = json_body(response).await;
    assert_eq!(body["inService"], false);
    assert_eq!(body["vehiclesFeed"], "unavailable");
}

#[tokio::test]
async fn health_fails_when_the_schedule_has_run_out() {
    let expired = || "2027-01-05T17:00:00Z".parse().unwrap();
    let response = send_at(expired, "GET", "/api/health", FRONTEND).await;
    assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(json_body(response).await["scheduleCoversToday"], false);
}
