//! Rules for live data: how old it is, whether a bus is moving, and what a
//! prediction means for a scheduled departure.

use std::collections::HashMap;

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;

use super::{
    geometry::straight_line_meters,
    ids::{StopId, TripId},
    schedule::{Departure, Point},
};

/// A trip as named by a live feed. It may not exist in our schedule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TripRef {
    pub trip_id: TripId,
    pub service_date: Option<NaiveDate>,
}

impl TripRef {
    /// The same trip ID runs on many days, so the date must match too.
    pub fn is(&self, departure: &Departure<'_>) -> bool {
        self.trip_id == departure.trip.id && self.service_date == Some(departure.service_date)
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

/// What a prediction says about one scheduled departure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outlook {
    /// No usable prediction: only the schedule is known.
    ScheduleOnly,
    Predicted(DateTime<Utc>),
    /// The bus has already left this stop.
    Passed,
    /// The trip is cancelled or will skip this stop.
    Canceled,
}

impl Outlook {
    /// `bus_is_here` says whether the bus was last seen at this stop.
    pub fn new(
        departure: &Departure<'_>,
        predictions: &[TripPrediction],
        bus_is_here: bool,
        limits: FreshnessLimits,
        now: DateTime<Utc>,
    ) -> Self {
        let Some(prediction) = predictions.iter().find(|p| p.trip.is(departure)) else {
            return Self::ScheduleOnly;
        };
        if prediction.canceled {
            return Self::Canceled;
        }
        let Some(updated_at) = prediction
            .updated_at
            .filter(|time| limits.check(Some(*time), now) == Freshness::Live)
        else {
            return Self::ScheduleOnly;
        };

        let here = departure.stop_time;
        let at_stop = prediction.stops.iter().find(|stop| {
            stop.sequence
                .is_none_or(|sequence| sequence == here.sequence)
                && stop.stop_id.as_ref() == Some(&here.stop_id)
        });
        match at_stop {
            Some(stop) if stop.skipped => Self::Canceled,
            Some(stop) => match stop.departure.or(stop.arrival) {
                Some(time) if has_left(updated_at - time, bus_is_here) => Self::Passed,
                Some(time) => Self::Predicted(time),
                None => Self::ScheduleOnly,
            },
            // The list starts later on, so this stop is done.
            None if prediction
                .stops
                .first()
                .and_then(|next| next.sequence)
                .is_some_and(|next| next > here.sequence) =>
            {
                Self::Passed
            }
            None => Self::ScheduleOnly,
        }
    }

    /// Whether someone at the stop could still catch this departure.
    pub fn is_upcoming(self, scheduled: DateTime<Utc>, now: DateTime<Utc>) -> bool {
        match self {
            Self::Passed => false,
            Self::Predicted(_) => true,
            Self::ScheduleOnly | Self::Canceled => scheduled >= now,
        }
    }
}

/// Decides whether a bus has left, from how far its prediction lies before its
/// own latest report.
///
/// MiWay keeps served stops in the list for a while, with times in the past.
/// But a time slightly in the past often means a bus about to arrive, and a
/// waiting bus can stay past its time. Recordings of the whole fleet showed
/// that one minute separates the two well. Telling someone that a bus has gone
/// when it hasn't is the worse mistake, so doubtful cases count as not left.
fn has_left(behind: Duration, bus_is_here: bool) -> bool {
    const MARGIN: Duration = Duration::seconds(60);
    /// A bus ending its loop is back beside the stop where it began, but much
    /// later than this.
    const LONGEST_WAIT: Duration = Duration::minutes(5);
    behind > if bus_is_here { LONGEST_WAIT } else { MARGIN }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::schedule::{Branch, StopTime, Trip};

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

    /// The outlook at 12:00 for stop B, third on a trip, scheduled for 12:05.
    fn outlook(change: impl FnOnce(&mut TripPrediction)) -> Outlook {
        outlook_with(false, change)
    }

    fn outlook_with(bus_is_here: bool, change: impl FnOnce(&mut TripPrediction)) -> Outlook {
        let trip = Trip {
            id: "t".into(),
            service_id: "wk".into(),
            headsign: String::new(),
            branch: Branch::Terragar,
            block_id: None,
            shape_id: None,
            stop_times: vec![StopTime {
                stop_id: "B".into(),
                sequence: 3,
                arrival: "12:05:00".parse().unwrap(),
                departure: "12:05:00".parse().unwrap(),
                can_board: true,
            }],
        };
        let service_date = "2026-12-24".parse().unwrap();
        let departure = Departure {
            trip: &trip,
            stop_time: &trip.stop_times[0],
            service_date,
            time: trip.stop_times[0].departure.on(service_date),
        };
        let stop = |sequence, id: &str, clock| StopPrediction {
            sequence: Some(sequence),
            stop_id: Some(id.into()),
            arrival: Some(at(clock)),
            departure: Some(at(clock)),
            skipped: false,
        };
        let mut prediction = TripPrediction {
            trip: TripRef {
                trip_id: "t".into(),
                service_date: Some(service_date),
            },
            canceled: false,
            updated_at: Some(at("11:59:45")),
            stops: vec![
                stop(2, "A", "12:06:00"),
                stop(3, "B", "12:08:00"),
                stop(4, "C", "12:09:00"),
            ],
        };
        change(&mut prediction);
        Outlook::new(
            &departure,
            &[prediction],
            bus_is_here,
            LIMITS,
            at("12:00:00"),
        )
    }

    #[test]
    fn uses_a_fresh_prediction() {
        assert_eq!(outlook(|_| {}), Outlook::Predicted(at("12:08:00")));
    }

    /// The bus last reported at 11:59:45.
    #[test]
    fn knows_when_a_bus_has_passed() {
        let predicted = |bus_is_here, clock| {
            outlook_with(bus_is_here, |p| p.stops[1].departure = Some(at(clock)))
        };
        // A little late, but not confirmed gone.
        assert_eq!(
            predicted(false, "11:58:45"),
            Outlook::Predicted(at("11:58:45"))
        );
        assert_eq!(predicted(false, "11:58:44"), Outlook::Passed);
        // Still waiting at the stop.
        assert_eq!(
            predicted(true, "11:56:00"),
            Outlook::Predicted(at("11:56:00"))
        );
        // Back beside the stop after a whole loop.
        assert_eq!(predicted(true, "11:40:00"), Outlook::Passed);
        // Served stops can also be left out.
        assert_eq!(outlook(|p| drop(p.stops.drain(..2))), Outlook::Passed);
    }

    #[test]
    fn falls_back_to_the_schedule_when_unsure() {
        let yesterday = "2026-12-23".parse().unwrap();
        let changes: [fn(&mut TripPrediction); 5] = [
            |p| p.trip.trip_id = "other".into(),
            |p| p.trip.service_date = None,
            |p| p.updated_at = Some(at("11:58:00")),
            |p| p.stops.clear(),
            |p| (p.stops[1].arrival, p.stops[1].departure) = (None, None),
        ];
        for change in changes {
            assert_eq!(outlook(change), Outlook::ScheduleOnly);
        }
        assert_eq!(
            outlook(|p| p.trip.service_date = Some(yesterday)),
            Outlook::ScheduleOnly
        );
    }

    #[test]
    fn reports_cancelled_trips_and_skipped_stops() {
        assert_eq!(outlook(|p| p.canceled = true), Outlook::Canceled);
        assert_eq!(outlook(|p| p.stops[1].skipped = true), Outlook::Canceled);
    }

    #[test]
    fn a_late_bus_is_still_upcoming_and_an_early_one_is_not() {
        let (now, past, future) = (at("12:00:00"), at("11:55:00"), at("12:05:00"));
        assert!(Outlook::Predicted(future).is_upcoming(past, now));
        assert!(Outlook::Predicted(past).is_upcoming(past, now));
        assert!(!Outlook::Passed.is_upcoming(future, now));
        assert!(!Outlook::ScheduleOnly.is_upcoming(past, now));
        assert!(Outlook::Canceled.is_upcoming(future, now));
    }
}
