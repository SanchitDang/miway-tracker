//! How far along its route each bus is.

use std::collections::HashMap;

use chrono::{DateTime, Duration, Utc};

use super::{
    geometry::Pass,
    live::{TripRef, VehicleReport},
    schedule::{Schedule, Visit},
};

/// How far a bus's reported position may lie from its route line.
const BUS_REACH: f64 = 60.0;

/// Possible places further apart than this mean that we don't know.
const LONGEST_DOUBT: f64 = 200.0;

/// Remembers where each bus could be.
///
/// Where the route passes close to itself, one report fits several places. All
/// of them are kept, and later reports rule out those the bus couldn't have
/// reached. Until only one is left, the progress is unknown.
#[derive(Debug, Default)]
pub struct ProgressTracker {
    seen: HashMap<String, Sighting>,
}

#[derive(Debug, Clone)]
struct Sighting {
    trip: TripRef,
    time: DateTime<Utc>,
    possible: Vec<Pass>,
}

impl Sighting {
    fn progress(&self) -> Option<f64> {
        let along = || self.possible.iter().map(|pass| pass.along);
        let spread = along().reduce(f64::max)? - along().reduce(f64::min)?;
        if spread > LONGEST_DOUBT {
            return None;
        }
        self.possible
            .iter()
            .min_by(|a, b| a.offset.total_cmp(&b.offset))
            .map(|pass| pass.along)
    }
}

impl ProgressTracker {
    /// Takes one complete feed and returns the progress of each bus, in order.
    /// Buses missing from the feed are forgotten.
    pub fn update(&mut self, schedule: &Schedule, reports: &[VehicleReport]) -> Vec<Option<f64>> {
        let mut seen = HashMap::new();
        let progress = reports
            .iter()
            .map(|report| {
                let sighting = self.locate(schedule, report)?;
                let progress = sighting.progress().map(|along| {
                    if is_pulling_in(schedule, &sighting, along) {
                        0.0
                    } else {
                        along
                    }
                });
                seen.insert(report.id.clone(), sighting);
                progress
            })
            .collect();
        self.seen = seen;
        progress
    }

    fn locate(&self, schedule: &Schedule, report: &VehicleReport) -> Option<Sighting> {
        let time = report.reported_at?;
        let trip = report.trip.as_ref()?;
        let previous = self.seen.get(&report.id).filter(|seen| seen.trip == *trip);
        if let Some(previous) = previous
            && time <= previous.time
        {
            return Some(previous.clone());
        }

        let passes = schedule
            .layout(&trip.trip_id)?
            .path
            .passes(report.position, BUS_REACH);
        let reachable = previous.map(|previous| {
            let mut passes = passes.clone();
            passes.retain(|pass| could_reach(previous, pass, time));
            passes
        });
        let possible = match reachable {
            Some(reachable) if !reachable.is_empty() => reachable,
            // First seen now, or it moved in a way we can't explain.
            _ => {
                let mut passes = passes;
                passes.retain(|pass| is_believable(schedule, trip, pass, time));
                passes
            }
        };
        (!possible.is_empty()).then(|| Sighting {
            trip: trip.clone(),
            time,
            possible,
        })
    }
}

fn could_reach(previous: &Sighting, pass: &Pass, time: DateTime<Utc>) -> bool {
    /// Metres per second, or 72 km/h. The streets here allow 60 at most.
    const TOP_SPEED: f64 = 20.0;
    /// Positions drift, even backwards.
    const DRIFT: f64 = 50.0;

    let seconds = (time - previous.time).num_seconds() as f64;
    previous.possible.iter().any(|before| {
        (before.along - DRIFT..=before.along + seconds * TOP_SPEED + 2.0 * DRIFT)
            .contains(&pass.along)
    })
}

/// MiWay can give a bus its next trip while it is still driving to the
/// platform, over the first part of that trip's line. It hasn't left yet.
fn is_pulling_in(schedule: &Schedule, sighting: &Sighting, along: f64) -> bool {
    const NEAR_START: f64 = 500.0;
    const LEAVES_EARLY: Duration = Duration::minutes(1);
    let start = || {
        let trip = schedule.trip(&sighting.trip.trip_id)?;
        Some(Visit::first(trip, sighting.trip.service_date?)?.departure())
    };
    along < NEAR_START && start().is_some_and(|start| sighting.time < start - LEAVES_EARLY)
}

/// A bus waiting to start its loop also stands where the loop ends. It can't
/// be there yet if that would make it far too early.
fn is_believable(schedule: &Schedule, trip: &TripRef, pass: &Pass, time: DateTime<Utc>) -> bool {
    const EARLIEST: Duration = Duration::minutes(10);
    let believable = || {
        let service_date = trip.service_date?;
        let layout = schedule.layout(&trip.trip_id)?;
        let trip = schedule.trip(&trip.trip_id)?;
        // The last stop that would already be behind the bus.
        let served = layout.stops.partition_point(|&stop| stop <= pass.along);
        // At or before the first stop, a bus may be waiting however long.
        if served <= 1 {
            return Some(true);
        }
        let scheduled = Visit::new(trip, service_date, served - 1)?.arrival();
        Some(scheduled.to_utc() - time <= EARLIEST)
    };
    // Without a service date there is nothing to compare with.
    believable().unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        schedule::Point,
        test_route::{at, report, schedule},
    };

    /// Progress after each report, given as a time and a latitude. The test
    /// route runs north from 43.50 to 43.52, then back beside itself.
    fn follow(reports: &[(&str, f64)]) -> Vec<Option<i64>> {
        let schedule = schedule();
        let mut tracker = ProgressTracker::default();
        reports
            .iter()
            .map(|&(clock, latitude)| {
                let report = report("t1", clock, latitude);
                tracker.update(&schedule, &[report])[0].map(|meters| meters.round() as i64)
            })
            .collect()
    }

    #[test]
    fn a_bus_waiting_to_start_is_not_at_the_end() {
        assert_eq!(follow(&[("11:58:00", 43.5000)]), [Some(0)]);
    }

    /// Seen in a recording: for 15 seconds, a bus due out in 7 minutes seemed
    /// to be 160 m past its first stop.
    #[test]
    fn a_bus_driving_to_the_platform_has_not_left() {
        assert_eq!(
            follow(&[("11:53:00", 43.5015), ("11:53:15", 43.5000)]),
            [Some(0), Some(0)]
        );
        assert_eq!(follow(&[("11:59:30", 43.5015)]), [Some(167)]);
    }

    #[test]
    fn stays_unsure_until_the_direction_is_clear() {
        // Halfway up the street, going out or coming back. Moving north then
        // shows that it is going out.
        assert_eq!(
            follow(&[
                ("12:20:00", 43.510),
                ("12:21:00", 43.512),
                ("12:22:00", 43.514)
            ]),
            [None, Some(1334), Some(1557)]
        );
        // From the far end there is only one way to go.
        assert_eq!(
            follow(&[("12:20:00", 43.520), ("12:21:00", 43.515)]),
            [Some(2224), Some(2780)]
        );
        // A known bus isn't confused by the other side of the street.
        assert_eq!(
            follow(&[
                ("12:00:30", 43.500),
                ("12:01:30", 43.510),
                ("12:02:30", 43.512)
            ]),
            [Some(0), Some(1112), Some(1334)]
        );
    }

    #[test]
    fn ignores_repeats_and_gives_up_off_the_route() {
        assert_eq!(
            follow(&[("12:00:30", 43.501), ("12:00:30", 43.501)]),
            [Some(111), Some(111)]
        );
        let mut lost = report("t1", "12:00:30", 43.501);
        lost.position = Point(43.501, -79.70);
        let mut tracker = ProgressTracker::default();
        assert_eq!(tracker.update(&schedule(), &[lost]), [None]);
    }

    #[test]
    fn starts_afresh_on_a_new_trip() {
        let schedule = schedule();
        let mut tracker = ProgressTracker::default();
        tracker.update(&schedule, &[report("t1", "12:29:00", 43.501)]);
        let next = report("t2", "12:29:30", 43.500);
        assert_eq!(next.reported_at, Some(at("12:29:30")));
        assert_eq!(tracker.update(&schedule, &[next]), [Some(0.0)]);
    }
}
