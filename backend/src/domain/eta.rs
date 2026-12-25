//! When a bus will reach a stop, and how we know.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;

use super::{
    geometry::straight_line_meters,
    live::{Bus, Freshness, FreshnessLimits, TripPrediction},
    schedule::{Schedule, Trip, Visit},
};

/// How close a bus must be to count as standing at a stop.
const AT_STOP_METERS: f64 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Estimate {
    pub time: DateTime<Utc>,
    pub source: Source,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// MiWay's own prediction.
    Miway,
    /// The bus's place on its route, continuing at the scheduled pace.
    Position,
    /// The same bus is still on the trip before.
    PreviousTrip,
}

/// What is known about one bus at one stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outlook {
    /// No usable live data: only the schedule is known.
    ScheduleOnly,
    Estimated(Estimate),
    /// The bus has already left this stop.
    Passed,
    /// The trip is cancelled or will skip this stop.
    Canceled,
}

impl Outlook {
    /// Whether someone at the stop could still catch this bus.
    pub fn is_upcoming(self, scheduled: DateTime<Utc>, now: DateTime<Utc>) -> bool {
        match self {
            Self::Passed => false,
            Self::Estimated(_) => true,
            Self::ScheduleOnly | Self::Canceled => scheduled >= now,
        }
    }

    /// The best time we have.
    pub fn expected(self, scheduled: DateTime<Utc>) -> DateTime<Utc> {
        match self {
            Self::Estimated(estimate) => estimate.time,
            Self::ScheduleOnly | Self::Passed | Self::Canceled => scheduled,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Moment {
    Arrival,
    Departure,
}

impl Moment {
    pub fn scheduled(self, visit: &Visit<'_>) -> DateTime<Utc> {
        match self {
            Self::Arrival => visit.arrival(),
            Self::Departure => visit.departure(),
        }
        .to_utc()
    }
}

/// Combines the schedule with one set of live data.
pub struct Estimator<'a> {
    pub schedule: &'a Schedule,
    pub buses: Vec<Bus<'a>>,
    pub predictions: &'a [TripPrediction],
    pub limits: FreshnessLimits,
    pub now: DateTime<Utc>,
}

/// Where a bus is, compared with a stop.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Before,
    /// At the stop, or so close that it could be.
    Here,
    Past,
    Unknown,
}

impl<'a> Estimator<'a> {
    /// The bus now running a trip, however old its report.
    pub fn bus_on(&self, trip: &Trip, service_date: NaiveDate) -> Option<&Bus<'a>> {
        self.buses.iter().find(|bus| {
            bus.report
                .trip
                .as_ref()
                .is_some_and(|reference| reference.is(trip, service_date))
        })
    }

    pub fn outlook(&self, visit: &Visit<'_>, moment: Moment) -> Outlook {
        match self.own_outlook(visit, moment) {
            Outlook::ScheduleOnly => self
                .estimate_from_previous_trip(visit, moment)
                .map_or(Outlook::ScheduleOnly, Outlook::Estimated),
            known => known,
        }
    }

    /// What this trip's own live data says.
    fn own_outlook(&self, visit: &Visit<'_>, moment: Moment) -> Outlook {
        let bus = self
            .bus_on(visit.trip, visit.service_date)
            .filter(|bus| self.is_live(bus.report.reported_at));
        let place = bus.map_or(Place::Unknown, |bus| self.place(bus, visit));
        let prediction = self
            .predictions
            .iter()
            .find(|p| p.trip.is(visit.trip, visit.service_date));

        let predicted = match prediction {
            Some(prediction) if prediction.canceled => Outlook::Canceled,
            Some(prediction) if self.is_live(prediction.updated_at) => {
                read_prediction(prediction, visit, moment, place)
            }
            _ => Outlook::ScheduleOnly,
        };
        match (predicted, place) {
            (Outlook::Canceled, _) => Outlook::Canceled,
            // Where the bus is beats what was predicted.
            (_, Place::Past) => Outlook::Passed,
            (Outlook::Passed | Outlook::ScheduleOnly, Place::Before) => bus
                .and_then(|bus| self.estimate_from_position(bus, visit, moment))
                .map_or(Outlook::ScheduleOnly, Outlook::Estimated),
            (predicted, _) => predicted,
        }
    }

    fn is_live(&self, reported_at: Option<DateTime<Utc>>) -> bool {
        self.limits.check(reported_at, self.now) == Freshness::Live
    }

    fn place(&self, bus: &Bus<'_>, visit: &Visit<'_>) -> Place {
        let along_route = || {
            let stops = &self.schedule.layout(&visit.trip.id)?.stops;
            Some(bus.progress? - stops.get(visit.index)?)
        };
        match along_route() {
            Some(ahead) if ahead > AT_STOP_METERS => Place::Past,
            Some(ahead) if ahead < -AT_STOP_METERS => Place::Before,
            Some(_) => Place::Here,
            None => self
                .schedule
                .stop(&visit.stop_time.stop_id)
                .filter(|stop| {
                    straight_line_meters(bus.report.position, stop.position) <= AT_STOP_METERS
                })
                .map_or(Place::Unknown, |_| Place::Here),
        }
    }

    /// Assumes that the rest of the way takes as long as scheduled.
    ///
    /// In a recording of 223 trips this did better than adding the bus's recent
    /// speed or pace, which mislead whenever it waits at a light.
    fn estimate_from_position(
        &self,
        bus: &Bus<'_>,
        visit: &Visit<'_>,
        moment: Moment,
    ) -> Option<Estimate> {
        let (progress, reported_at) = (bus.progress?, bus.report.reported_at?);
        let stops = &self.schedule.layout(&visit.trip.id)?.stops;
        let scheduled_at = |index| Visit::new(visit.trip, visit.service_date, index);

        // The stops on either side of the bus.
        let next = stops
            .partition_point(|&stop| stop <= progress)
            .clamp(1, stops.len().checked_sub(1)?);
        let (from, to) = (stops[next - 1], stops[next]);
        let share = if to > from {
            ((progress - from) / (to - from)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let left = scheduled_at(next - 1)?.departure().to_utc();
        let gap = scheduled_at(next)?.arrival().to_utc() - left;
        let here = left + Duration::milliseconds((gap.num_milliseconds() as f64 * share) as i64);

        // A bus still at its first stop won't leave before it should.
        let waiting = progress <= stops.first()? + AT_STOP_METERS;
        let start = if waiting {
            reported_at.max(left)
        } else {
            reported_at
        };
        Some(Estimate {
            time: start + (moment.scheduled(visit) - here).max(Duration::zero()),
            source: Source::Position,
        })
    }

    /// Uses the bus's trip before this one, if it is on that now.
    fn estimate_from_previous_trip(&self, visit: &Visit<'_>, moment: Moment) -> Option<Estimate> {
        // Live data for this trip would mean that the previous one is over.
        if self.bus_on(visit.trip, visit.service_date).is_some() {
            return None;
        }
        let previous = self
            .schedule
            .previous_in_block(visit.trip, visit.service_date)
            .filter(|previous| self.schedule.turns_around(previous, visit.trip))?;
        let end = Visit::last(previous, visit.service_date)?;
        match self.own_outlook(&end, Moment::Arrival) {
            Outlook::Estimated(arrival) => self.after_arrival(arrival.time, visit, moment),
            _ => None,
        }
    }

    /// The time at a stop for a bus that must first arrive to begin the trip.
    /// It leaves on time if it can, and otherwise runs late by the difference.
    pub fn after_arrival(
        &self,
        arrival: DateTime<Utc>,
        visit: &Visit<'_>,
        moment: Moment,
    ) -> Option<Estimate> {
        let start = Visit::first(visit.trip, visit.service_date)?
            .departure()
            .to_utc();
        let delay = (arrival - start).max(Duration::zero());
        Some(Estimate {
            time: moment.scheduled(visit) + delay,
            source: Source::PreviousTrip,
        })
    }
}

fn read_prediction(
    prediction: &TripPrediction,
    visit: &Visit<'_>,
    moment: Moment,
    place: Place,
) -> Outlook {
    let here = visit.stop_time;
    let at_stop = prediction.stops.iter().find(|stop| {
        stop.sequence
            .is_none_or(|sequence| sequence == here.sequence)
            && stop.stop_id.as_ref() == Some(&here.stop_id)
    });
    match at_stop {
        Some(stop) if stop.skipped => Outlook::Canceled,
        Some(stop) => {
            let time = match moment {
                Moment::Arrival => stop.arrival.or(stop.departure),
                Moment::Departure => stop.departure.or(stop.arrival),
            };
            match (time, prediction.updated_at) {
                (Some(time), Some(updated_at)) if has_left(updated_at - time, place) => {
                    Outlook::Passed
                }
                (Some(time), _) => Outlook::Estimated(Estimate {
                    time,
                    source: Source::Miway,
                }),
                (None, _) => Outlook::ScheduleOnly,
            }
        }
        // The list starts later on, so this stop is done.
        None if prediction
            .stops
            .first()
            .and_then(|next| next.sequence)
            .is_some_and(|next| next > here.sequence) =>
        {
            Outlook::Passed
        }
        None => Outlook::ScheduleOnly,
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
fn has_left(behind: Duration, place: Place) -> bool {
    const MARGIN: Duration = Duration::seconds(60);
    /// A bus ending its loop is back beside the stop where it began, but much
    /// later than this.
    const LONGEST_WAIT: Duration = Duration::minutes(5);
    behind
        > if place == Place::Here {
            LONGEST_WAIT
        } else {
            MARGIN
        }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        live::{Motion, StopPrediction, TripRef, VehicleReport},
        schedule::ScheduleData,
        test_route::{LIMITS, at, data, report},
    };

    const NOW: &str = "12:06:00";

    /// The live data for one test. Trip t1 leaves A at 12:00 and calls at B at
    /// 12:10, C at 12:20 and D at 12:30. The same bus then runs t2.
    struct Scene {
        data: ScheduleData,
        bus: Option<(VehicleReport, Option<f64>)>,
        predictions: Vec<TripPrediction>,
    }

    impl Scene {
        fn new() -> Self {
            Self {
                data: data(),
                bus: None,
                predictions: Vec::new(),
            }
        }

        /// Places the bus on t1, seen 15 seconds ago.
        fn bus_at(mut self, progress: Option<f64>) -> Self {
            // Far from every stop, so that only progress can place it.
            self.bus = Some((report("t1", "12:05:45", 43.6), progress));
            self
        }

        fn predict(mut self, change: impl FnOnce(&mut TripPrediction)) -> Self {
            let stop = |sequence, id: &str, clock| StopPrediction {
                sequence: Some(sequence),
                stop_id: Some(id.into()),
                arrival: Some(at(clock)),
                departure: Some(at(clock)),
                skipped: false,
            };
            let mut prediction = TripPrediction {
                trip: TripRef {
                    trip_id: "t1".into(),
                    service_date: Some("2026-12-24".parse().unwrap()),
                },
                canceled: false,
                updated_at: Some(at("12:05:45")),
                stops: vec![
                    stop(0, "A", "12:02:00"),
                    stop(1, "B", "12:13:00"),
                    stop(2, "C", "12:23:00"),
                    stop(3, "D", "12:34:00"),
                ],
            };
            change(&mut prediction);
            self.predictions.push(prediction);
            self
        }

        fn outlook(self, trip: &str, index: usize) -> Outlook {
            let schedule = Schedule::new(self.data).unwrap();
            let trip = schedule.trip(&trip.into()).unwrap();
            let visit = Visit::new(trip, "2026-12-24".parse().unwrap(), index).unwrap();
            let buses = self.bus.iter().map(|(report, progress)| Bus {
                report,
                motion: Motion::Unknown,
                progress: *progress,
            });
            Estimator {
                schedule: &schedule,
                buses: buses.collect(),
                predictions: &self.predictions,
                limits: LIMITS,
                now: at(NOW),
            }
            .outlook(&visit, Moment::Departure)
        }
    }

    fn estimated(clock: &str, source: Source) -> Outlook {
        Outlook::Estimated(Estimate {
            time: at(clock),
            source,
        })
    }

    #[test]
    fn prefers_miways_prediction() {
        let outlook = Scene::new().bus_at(Some(500.0)).predict(|_| {});
        assert_eq!(
            outlook.outlook("t1", 1),
            estimated("12:13:00", Source::Miway)
        );
    }

    #[test]
    fn without_progress_judges_by_the_bus_report() {
        // The bus last reported at 12:05:45.
        let at_b = |clock| {
            Scene::new()
                .predict(|p| p.stops[1].departure = Some(at(clock)))
                .outlook("t1", 1)
        };
        // A little late, but not confirmed gone.
        assert_eq!(at_b("12:04:45"), estimated("12:04:45", Source::Miway));
        assert_eq!(at_b("12:04:44"), Outlook::Passed);
        // Served stops can also be left out.
        let shortened = Scene::new().predict(|p| drop(p.stops.drain(..2)));
        assert_eq!(shortened.outlook("t1", 1), Outlook::Passed);
        // Standing at the stop.
        let mut waiting = Scene::new()
            .bus_at(None)
            .predict(|p| p.stops[1].departure = Some(at("12:02:00")));
        waiting.bus = Some((report("t1", "12:05:45", 43.51), None));
        assert_eq!(
            waiting.outlook("t1", 1),
            estimated("12:02:00", Source::Miway)
        );
    }

    /// B is 1,112 m along the route.
    #[test]
    fn where_the_bus_is_beats_the_prediction() {
        // Just gone, although it was predicted for later.
        let gone = Scene::new().bus_at(Some(1_200.0)).predict(|_| {});
        assert_eq!(gone.outlook("t1", 1), Outlook::Passed);
        // Predicted to have left, but still on its way.
        let coming = Scene::new()
            .bus_at(Some(556.0))
            .predict(|p| p.stops[1].departure = Some(at("12:02:00")));
        assert!(matches!(
            coming.outlook("t1", 1),
            Outlook::Estimated(Estimate {
                source: Source::Position,
                ..
            })
        ));
    }

    #[test]
    fn estimates_from_the_position_at_the_scheduled_pace() {
        // Halfway from A to B, with 5 and 15 scheduled minutes left.
        let halfway = |index| Scene::new().bus_at(Some(556.0)).outlook("t1", index);
        for (index, expected) in [(1, at("12:10:45")), (2, at("12:20:45"))] {
            let Outlook::Estimated(estimate) = halfway(index) else {
                panic!("no estimate");
            };
            assert_eq!(estimate.source, Source::Position);
            assert!((estimate.time - expected).num_seconds().abs() <= 1);
        }
    }

    #[test]
    fn a_bus_waiting_to_start_does_not_leave_early() {
        // t2 leaves A at 12:32 and reaches B at 12:42.
        let mut scene = Scene::new();
        scene.bus = Some((report("t2", "12:05:45", 43.5), Some(0.0)));
        assert_eq!(
            scene.outlook("t2", 1),
            estimated("12:42:00", Source::Position)
        );
    }

    #[test]
    fn carries_lateness_over_from_the_previous_trip() {
        let late = |clock| {
            Scene::new()
                .predict(|p| p.stops[3].arrival = Some(at(clock)))
                .outlook("t2", 1)
        };
        assert_eq!(
            late("12:36:00"),
            estimated("12:46:00", Source::PreviousTrip)
        );
        // The pause at Meadowvale absorbs a short delay.
        assert_eq!(
            late("12:31:00"),
            estimated("12:42:00", Source::PreviousTrip)
        );
        // Another bus's lateness says nothing.
        let mut other = Scene::new().predict(|_| {});
        other.data.trips[1].block_id = Some("other".into());
        assert_eq!(other.outlook("t2", 1), Outlook::ScheduleOnly);
    }

    #[test]
    fn falls_back_to_the_schedule_when_unsure() {
        let changes: [fn(&mut TripPrediction); 5] = [
            |p| p.trip.trip_id = "other".into(),
            |p| p.trip.service_date = Some("2026-12-23".parse().unwrap()),
            |p| p.updated_at = Some(at("12:04:00")),
            |p| p.stops.clear(),
            |p| (p.stops[1].arrival, p.stops[1].departure) = (None, None),
        ];
        for change in changes {
            let outlook = Scene::new().predict(change).outlook("t1", 1);
            assert_eq!(outlook, Outlook::ScheduleOnly);
        }
        // An old position is no better.
        let mut old = Scene::new().bus_at(Some(556.0));
        old.bus = Some((report("t1", "12:04:00", 43.505), Some(556.0)));
        assert_eq!(old.outlook("t1", 1), Outlook::ScheduleOnly);
    }

    #[test]
    fn reports_cancelled_trips_and_skipped_stops() {
        let canceled = Scene::new()
            .bus_at(Some(556.0))
            .predict(|p| p.canceled = true);
        assert_eq!(canceled.outlook("t1", 1), Outlook::Canceled);
        let skipped = Scene::new().predict(|p| p.stops[1].skipped = true);
        assert_eq!(skipped.outlook("t1", 1), Outlook::Canceled);
    }

    #[test]
    fn a_late_bus_is_still_upcoming_and_an_early_one_is_not() {
        let (now, past, future) = (at("12:00:00"), at("11:55:00"), at("12:05:00"));
        assert!(estimated("12:05:00", Source::Miway).is_upcoming(past, now));
        assert!(estimated("11:55:00", Source::Miway).is_upcoming(past, now));
        assert!(!Outlook::Passed.is_upcoming(future, now));
        assert!(!Outlook::ScheduleOnly.is_upcoming(past, now));
        assert!(Outlook::Canceled.is_upcoming(future, now));
    }
}
