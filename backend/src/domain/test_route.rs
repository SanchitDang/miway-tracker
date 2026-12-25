//! A small invented route for tests. It runs north from A (43.50) past B
//! (43.51) to C (43.52), then back down the same street to D, beside A.

use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};

use super::{
    live::{FreshnessLimits, TripRef, VehicleReport},
    schedule::{Point, Schedule, ScheduleData},
};

pub const LIMITS: FreshnessLimits = FreshnessLimits {
    live: Duration::seconds(90),
    stale: Duration::seconds(300),
};

pub fn at(clock: &str) -> DateTime<Utc> {
    format!("2026-12-24T{clock}-05:00").parse().unwrap()
}

/// Calls at the given stops, ten minutes apart. `start` is minutes after noon.
fn trip(id: &str, branch: &str, block: &str, start: u32, stops: &[&str]) -> Value {
    let calls: Vec<_> = stops
        .iter()
        .enumerate()
        .map(|(sequence, stop)| {
            let time = 43_200 + (start + 10 * sequence as u32) * 60;
            json!({ "stop_id": stop, "sequence": sequence, "arrival": time,
                    "departure": time, "can_board": *stop != "D" })
        })
        .collect();
    json!({ "id": id, "service_id": "wk", "headsign": branch, "branch": branch,
            "block_id": block, "shape_id": "street", "stop_times": calls })
}

/// Bus one runs t1 (Terragar, 12:00) then t2 (Copenhagen, 12:32). Bus two runs
/// t3 (Terragar, 12:20) then stops. Bus three runs t4 (Copenhagen, 12:55).
/// Terragar calls at B and C, Copenhagen at X and Y.
pub fn data() -> ScheduleData {
    let stop =
        |id: &str, latitude: f64| json!({ "id": id, "name": id, "position": [latitude, -79.75] });
    serde_json::from_value(json!({
        "etag": null,
        "route": { "id": "90", "short_name": "90", "long_name": "Loop" },
        "calendar": { "valid_from": "2026-12-21", "valid_to": "2026-12-31",
                      "services": { "wk": ["2026-12-24"] } },
        "stops": [stop("A", 43.50), stop("B", 43.51), stop("C", 43.52), stop("D", 43.50),
                  stop("X", 43.51), stop("Y", 43.52)],
        "shapes": { "street": [[43.50, -79.75], [43.52, -79.75], [43.50, -79.75]] },
        "trips": [trip("t1", "terragar", "one", 0, &["A", "B", "C", "D"]),
                  trip("t2", "copenhagen", "one", 32, &["A", "X", "Y", "D"]),
                  trip("t3", "terragar", "two", 20, &["A", "B", "C", "D"]),
                  trip("t4", "copenhagen", "three", 55, &["A", "X", "Y", "D"])]
    }))
    .unwrap()
}

pub fn schedule() -> Schedule {
    Schedule::new(data()).unwrap()
}

/// A bus on one of the trips, somewhere along the street.
pub fn report(trip: &str, clock: &str, latitude: f64) -> VehicleReport {
    VehicleReport {
        id: "bus".to_owned(),
        label: None,
        trip: Some(TripRef {
            trip_id: trip.into(),
            service_date: Some("2026-12-24".parse().unwrap()),
        }),
        position: Point(latitude, -79.75),
        bearing: None,
        speed: None,
        reported_at: Some(at(clock)),
    }
}
