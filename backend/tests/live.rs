//! Live endpoints, with a local server in place of MiWay.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode},
    routing::get,
};
use chrono::{DateTime, Duration, Utc};
use prost::Message;
use serde_json::{Value, json};
use tower::ServiceExt;
use whereismybus_backend::{
    api::{self, AppState},
    config::Config,
    domain::{live::FreshnessLimits, schedule::Schedule},
    gtfs::realtime::{
        FeedEntity, FeedHeader, FeedMessage, Position, StopTimeEvent, StopTimeUpdate,
        TripDescriptor, TripUpdate, VehicleDescriptor, VehiclePosition,
    },
    services::{live_feed::LiveFeed, schedule_store::ScheduleStore},
};

const LIMITS: FreshnessLimits = FreshnessLimits {
    live: Duration::seconds(90),
    stale: Duration::seconds(300),
};

/// Thursday 24 December, 12:05 in Toronto.
fn now() -> DateTime<Utc> {
    at("12:05:00")
}

fn at(clock: &str) -> DateTime<Utc> {
    format!("2026-12-24T{clock}-05:00").parse().unwrap()
}

/// Trips leave A at 12:00, 12:10 and 13:00, then call at B and C at ten-minute
/// intervals.
fn schedule() -> Schedule {
    let trip = |id: &str, branch: &str, start: u32| {
        let call = |stop: &str, sequence: u32| {
            let time = start + sequence * 600;
            json!({ "stop_id": stop, "sequence": sequence, "arrival": time,
                    "departure": time, "can_board": stop != "C" })
        };
        json!({ "id": id, "service_id": "wk", "headsign": format!("90 {branch}"),
                "branch": branch, "block_id": null, "shape_id": null,
                "stop_times": [call("A", 0), call("B", 1), call("C", 2)] })
    };
    let stop =
        |id: &str, latitude: f64| json!({ "id": id, "name": id, "position": [latitude, -79.75] });
    let data = json!({
        "etag": null,
        "route": { "id": "90", "short_name": "90", "long_name": "Loop" },
        "calendar": { "valid_from": "2026-12-21", "valid_to": "2026-12-31",
                      "services": { "wk": ["2026-12-24"] } },
        "stops": [stop("A", 43.50), stop("B", 43.51), stop("C", 43.52)],
        "shapes": {},
        "trips": [trip("t1", "terragar", 43_200), trip("t2", "copenhagen", 43_800),
                  trip("t3", "terragar", 46_800)]
    });
    Schedule::new(serde_json::from_value(data).unwrap()).unwrap()
}

fn seconds(time: DateTime<Utc>) -> u64 {
    time.timestamp() as u64
}

fn descriptor(trip: &str) -> TripDescriptor {
    TripDescriptor {
        trip_id: Some(trip.to_owned()),
        start_date: Some("20261224".to_owned()),
        schedule_relationship: None,
        route_id: Some("90".to_owned()),
    }
}

fn bus(id: &str, trip: &str, latitude: f32, reported: &str) -> FeedEntity {
    FeedEntity {
        id: id.to_owned(),
        trip_update: None,
        vehicle: Some(VehiclePosition {
            trip: Some(descriptor(trip)),
            position: Some(Position {
                latitude,
                longitude: -79.75,
                bearing: None,
                speed: Some(10.0),
            }),
            timestamp: Some(seconds(at(reported))),
            vehicle: Some(VehicleDescriptor {
                id: Some(id.to_owned()),
                label: Some(format!("label-{id}")),
            }),
        }),
    }
}

/// Predicted times at A, B and C, as reported at 12:04:50.
fn prediction(trip: &str, times: [&str; 3]) -> FeedEntity {
    FeedEntity {
        id: trip.to_owned(),
        vehicle: None,
        trip_update: Some(TripUpdate {
            trip: Some(descriptor(trip)),
            timestamp: Some(seconds(at("12:04:50"))),
            stop_time_update: ["A", "B", "C"]
                .into_iter()
                .zip(times)
                .enumerate()
                .map(|(sequence, (stop, time))| StopTimeUpdate {
                    stop_sequence: Some(sequence as u32),
                    stop_id: Some(stop.to_owned()),
                    arrival: None,
                    departure: Some(StopTimeEvent {
                        time: Some(at(time).timestamp()),
                    }),
                    schedule_relationship: None,
                })
                .collect(),
        }),
    }
}

fn feed(published: &str, entity: Vec<FeedEntity>) -> Vec<u8> {
    FeedMessage {
        header: Some(FeedHeader {
            timestamp: Some(seconds(at(published))),
        }),
        entity,
    }
    .encode_to_vec()
}

struct App {
    router: Router,
    downloads: Arc<AtomicUsize>,
}

impl App {
    async fn new(vehicles: Vec<u8>, predictions: Vec<u8>) -> Self {
        let downloads = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&downloads);
        let miway = Router::new()
            .route(
                "/vehicles",
                get(async move || {
                    counter.fetch_add(1, Ordering::SeqCst);
                    // Long enough for simultaneous requests to overlap.
                    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    vehicles.clone()
                }),
            )
            .route("/predictions", get(async move || predictions.clone()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, miway).await.unwrap() });

        let config = Config {
            port: 0,
            allowed_origins: vec![],
            freshness: LIMITS,
        };
        let live = LiveFeed::new(&format!("{base}/vehicles"), &format!("{base}/predictions"));
        let state = AppState {
            schedules: Arc::new(ScheduleStore::new(schedule())),
            live: Arc::new(live.unwrap()),
            freshness: LIMITS,
            now,
        };
        Self {
            router: api::router(&config, state),
            downloads,
        }
    }

    async fn get(&self, path: &str) -> (StatusCode, Value) {
        let request = Request::builder().uri(path).body(Body::empty()).unwrap();
        let response = self.router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 1 << 20).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap())
    }
}

const VEHICLES: &str = "/api/v1/routes/90/vehicles";

#[tokio::test]
async fn describes_live_buses_and_hides_expired_ones() {
    let vehicles = vec![
        bus("live", "t1", 43.511, "12:04:40"),
        bus("stale", "t2", 43.50, "12:02:00"),
        bus("expired", "t2", 43.50, "11:59:00"),
        bus("new-trip", "not-in-schedule", 43.50, "12:04:40"),
    ];
    let app = App::new(feed("12:04:50", vehicles), feed("12:04:50", vec![])).await;
    let (status, body) = app.get(VEHICLES).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["feedStatus"], "ok");
    assert_eq!(body["expiredCount"], 1);
    assert_eq!(body["staleAfterSeconds"], 90);
    assert_eq!(body["expiresAfterSeconds"], 300);

    let [live, stale, new_trip] = &body["vehicles"].as_array().unwrap()[..] else {
        panic!("{body}");
    };
    assert_eq!(live["label"], "label-live");
    assert_eq!(live["branch"], "terragar");
    assert_eq!(live["freshness"], "live");
    assert_eq!(live["ageSeconds"], 20);
    assert_eq!(live["speedKmh"], 36);
    assert_eq!(live["motion"], "moving");
    assert_eq!(live["nearestStop"]["id"], "B");
    assert_eq!(live["straightLineMetersToMeadowvale"], 1223);
    // This schedule has no route lines, so the distance to drive is unknown.
    assert_eq!(live["routeMetersToMeadowvale"], Value::Null);
    assert_eq!(
        live["meadowvaleArrival"],
        json!({ "scheduledTime": "2026-12-24T12:20:00-05:00", "estimatedTime": null })
    );

    // An old speed says nothing about now.
    assert_eq!(stale["freshness"], "stale");
    assert_eq!(stale["speedKmh"], Value::Null);
    assert_eq!(stale["motion"], "unknown");

    // A bus on an unknown trip once broke the whole list in the old app.
    assert_eq!(new_trip["tripId"], "not-in-schedule");
    assert_eq!(new_trip["headsign"], Value::Null);
    assert_eq!(new_trip["branch"], "other");
}

#[tokio::test]
async fn simultaneous_requests_share_one_download() {
    let app = App::new(feed("12:04:50", vec![]), feed("12:04:50", vec![])).await;
    let (first, second, third) =
        tokio::join!(app.get(VEHICLES), app.get(VEHICLES), app.get("/api/health"));
    for (status, _) in [first, second, third] {
        assert_eq!(status, StatusCode::OK);
    }
    app.get(VEHICLES).await;
    assert_eq!(app.downloads.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn departures_follow_the_predictions() {
    let predictions = vec![
        // Due at 12:00 but still standing at A.
        prediction("t1", ["12:03:00", "12:16:00", "12:26:00"]),
        // Due at 12:10 but left A early.
        prediction("t2", ["12:02:00", "12:12:00", "12:22:00"]),
    ];
    let vehicles = vec![
        bus("one", "t1", 43.50, "12:04:50"),
        bus("two", "t2", 43.505, "12:04:50"),
    ];
    let app = App::new(feed("12:04:50", vehicles), feed("12:04:50", predictions)).await;

    let (_, body) = app.get("/api/v1/stops/A/departures").await;
    assert_eq!(body["predictionsStatus"], "ok");
    let summary = |body: &Value| -> Vec<Value> {
        let departures = body["departures"].as_array().unwrap();
        departures
            .iter()
            .map(|d| json!([d["tripId"], d["status"], d["vehicle"]["label"]]))
            .collect()
    };
    assert_eq!(
        summary(&body),
        [
            json!(["t1", "due", "label-one"]),
            json!(["t3", "scheduled", null])
        ]
    );

    // At B the early bus now comes before the late one.
    let (_, body) = app.get("/api/v1/stops/B/departures").await;
    assert_eq!(
        summary(&body),
        [
            json!(["t2", "predicted", "label-two"]),
            json!(["t1", "predicted", "label-one"]),
            json!(["t3", "scheduled", null])
        ]
    );
    assert_eq!(
        body["departures"][0]["predictedDeparture"],
        "2026-12-24T12:12:00-05:00"
    );

    // A whole day keeps the bus that left.
    let (_, body) = app.get("/api/v1/stops/A/departures?date=2026-12-24").await;
    assert_eq!(body["departures"][1]["status"], "departed");
}

#[tokio::test]
async fn reports_unusable_feeds_without_inventing_data() {
    for (vehicles, name) in [
        (b"<html>Sorry</html>".to_vec(), "malformed"),
        (Vec::new(), "empty"),
        (feed("11:50:00", vec![]), "too old"),
    ] {
        let app = App::new(vehicles, feed("12:04:50", vec![])).await;
        let (status, body) = app.get(VEHICLES).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{name}");
        assert_eq!(body["error"]["code"], "LIVE_UNAVAILABLE", "{name}");
        assert_eq!(body["error"]["retryable"], true, "{name}");

        // Buses are running at 12:05, so the monitor should raise an alert.
        let (status, body) = app.get("/api/health").await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{name}");
        assert_eq!(body["status"], "degraded", "{name}");
    }
}

#[tokio::test]
async fn health_is_ok_when_no_bus_is_reporting() {
    let app = App::new(feed("12:04:50", vec![]), feed("12:04:50", vec![])).await;
    let (status, body) = app.get("/api/health").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["inService"], true);
}
