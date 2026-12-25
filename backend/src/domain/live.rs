//! Live data as MiWay reports it, how old it is, and whether a bus is moving.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;

use super::{
    geometry::straight_line_meters,
    ids::{StopId, TripId},
    schedule::{Point, Trip},
};

/// A trip as named by a live feed. It may not exist in our schedule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TripRef {
    pub trip_id: TripId,
    pub service_date: Option<NaiveDate>,
}

impl TripRef {
    /// The same trip ID runs on many days, so the date must match too.
    pub fn is(&self, trip: &Trip, service_date: NaiveDate) -> bool {
        self.trip_id == trip.id && self.service_date == Some(service_date)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VehicleReport {
    pub id: String,
    pub label: Option<String>,
    pub trip: Option<TripRef>,
    pub position: Point,
    pub bearing: Option<f32>,
    /// Metres per second. `None` means not reported, never stopped.
    pub speed: Option<f32>,
    pub reported_at: Option<DateTime<Utc>>,
}

/// A bus's report with what we worked out from earlier ones.
#[derive(Debug, Clone, Copy)]
pub struct Bus<'a> {
    pub report: &'a VehicleReport,
    pub motion: Motion,
    /// Metres driven along its trip's route line. `None` if not known for sure.
    pub progress: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TripPrediction {
    pub trip: TripRef,
    pub canceled: bool,
    pub updated_at: Option<DateTime<Utc>>,
    /// Stops the bus has already served are usually left out.
    pub stops: Vec<StopPrediction>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StopPrediction {
    pub sequence: Option<u32>,
    pub stop_id: Option<StopId>,
    pub arrival: Option<DateTime<Utc>>,
    pub departure: Option<DateTime<Utc>>,
    pub skipped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Freshness {
    Live,
    Stale,
    /// Too old to show.
    Expired,
    /// The report has no usable time.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreshnessLimits {
    pub live: Duration,
    pub stale: Duration,
}

impl FreshnessLimits {
    pub fn check(&self, reported_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> Freshness {
        // Clocks differ slightly, but a report from well into the future says
        // nothing about its real age.
        const CLOCK_DIFFERENCE: Duration = Duration::seconds(60);
        match reported_at.map(|time| now - time) {
            Some(age) if age < -CLOCK_DIFFERENCE => Freshness::Unknown,
            Some(age) if age <= self.live => Freshness::Live,
            Some(age) if age <= self.stale => Freshness::Stale,
            Some(_) => Freshness::Expired,
            None => Freshness::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    Moving,
    Stopped,
    Unknown,
}

/// Remembers each bus's last two reports, to see movement when MiWay sends no
/// speed.
#[derive(Debug, Default)]
pub struct MotionTracker {
    seen: HashMap<String, Track>,
}

#[derive(Debug, Clone, Copy)]
struct Sighting {
    time: DateTime<Utc>,
    position: Point,
}

#[derive(Debug, Clone, Copy)]
struct Track {
    latest: Sighting,
    previous: Option<Sighting>,
}

impl MotionTracker {
    /// Takes one complete feed and returns the motion of each bus, in order.
    /// Buses missing from the feed are forgotten.
    pub fn update(&mut self, reports: &[VehicleReport]) -> Vec<Motion> {
        let mut seen = HashMap::new();
        let motions = reports
            .iter()
            .map(|report| {
                let track = report.reported_at.map(|time| {
                    let latest = Sighting {
                        time,
                        position: report.position,
                    };
                    match self.seen.get(&report.id) {
                        // The same report again teaches us nothing new.
                        Some(track) if time <= track.latest.time => *track,
                        Some(track) => Track {
                            latest,
                            previous: Some(track.latest),
                        },
                        None => Track {
                            latest,
                            previous: None,
                        },
                    }
                });
                if let Some(track) = track {
                    seen.insert(report.id.clone(), track);
                }
                motion(report.speed, track)
            })
            .collect();
        self.seen = seen;
        motions
    }
}

fn motion(speed: Option<f32>, track: Option<Track>) -> Motion {
    /// Slower than walking pace counts as stopped.
    const MOVING_SPEED: f32 = 1.0;
    /// GPS drifts by several metres while a bus stands still.
    const MOVING_METERS: f64 = 25.0;
    /// Older sightings say little about what the bus is doing now.
    const LONGEST_GAP: Duration = Duration::seconds(120);

    if let Some(speed) = speed {
        return if speed >= MOVING_SPEED {
            Motion::Moving
        } else {
            Motion::Stopped
        };
    }
    match track {
        Some(Track {
            latest,
            previous: Some(previous),
        }) if latest.time - previous.time <= LONGEST_GAP => {
            if straight_line_meters(previous.position, latest.position) >= MOVING_METERS {
                Motion::Moving
            } else {
                Motion::Stopped
            }
        }
        _ => Motion::Unknown,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: FreshnessLimits = FreshnessLimits {
        live: Duration::seconds(90),
        stale: Duration::seconds(300),
    };

    fn at(clock: &str) -> DateTime<Utc> {
        format!("2026-12-24T{clock}-05:00").parse().unwrap()
    }

    fn report(clock: &str, latitude: f64, speed: Option<f32>) -> VehicleReport {
        VehicleReport {
            id: "bus".to_owned(),
            label: None,
            trip: None,
            position: Point(latitude, -79.75),
            bearing: None,
            speed,
            reported_at: Some(at(clock)),
        }
    }

    #[test]
    fn old_reports_are_never_live() {
        let now = at("12:10:00");
        for (reported, expected) in [
            (Some("12:10:30"), Freshness::Live),
            (Some("12:08:30"), Freshness::Live),
            (Some("12:08:29"), Freshness::Stale),
            (Some("12:05:00"), Freshness::Stale),
            (Some("12:04:59"), Freshness::Expired),
            (Some("12:11:01"), Freshness::Unknown),
            (None, Freshness::Unknown),
        ] {
            assert_eq!(
                LIMITS.check(reported.map(at), now),
                expected,
                "{reported:?}"
            );
        }
    }

    #[test]
    fn trusts_a_reported_speed() {
        let mut tracker = MotionTracker::default();
        let mut motion = |speed| tracker.update(&[report("12:00:00", 43.5, Some(speed))])[0];
        assert_eq!(motion(8.0), Motion::Moving);
        assert_eq!(motion(0.4), Motion::Stopped);
        assert_eq!(motion(0.0), Motion::Stopped);
    }

    #[test]
    fn without_a_speed_compares_two_reports() {
        let mut tracker = MotionTracker::default();
        let mut motion = |clock, latitude| tracker.update(&[report(clock, latitude, None)])[0];
        assert_eq!(motion("12:00:00", 43.5000), Motion::Unknown);
        assert_eq!(motion("12:00:00", 43.5000), Motion::Unknown);
        assert_eq!(motion("12:00:30", 43.5010), Motion::Moving);
        // The same report again must not look like a stop.
        assert_eq!(motion("12:00:30", 43.5010), Motion::Moving);
        assert_eq!(motion("12:01:00", 43.5011), Motion::Stopped);
        // After a long silence we can't tell.
        assert_eq!(motion("12:09:00", 43.5100), Motion::Unknown);
    }

    #[test]
    fn forgets_buses_that_leave_the_feed() {
        let mut tracker = MotionTracker::default();
        tracker.update(&[report("12:00:00", 43.5, None)]);
        tracker.update(&[]);
        assert!(tracker.seen.is_empty());
    }
}
