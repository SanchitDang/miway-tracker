//! Trips between two places, where a place is a set of stops.
//!
//! Both loops begin and end at Meadowvale, so a journey is either one ride or
//! two rides that meet there.

use chrono::{DateTime, Duration, NaiveDate, Utc};

use super::{
    eta::{Estimate, Estimator, Moment, Outlook},
    ids::StopId,
    schedule::{Trip, Visit},
};

/// The time needed to change between two buses at Meadowvale.
const TIME_TO_CHANGE: Duration = Duration::minutes(2);
const LONGEST_CHANGE: Duration = Duration::minutes(60);

/// How late a bus can be and still be listed, if live data confirms it.
pub const LONGEST_DELAY: Duration = Duration::minutes(60);

/// A bus at a stop, with what we know about the time.
#[derive(Debug, Clone, Copy)]
pub struct Call<'a> {
    pub visit: Visit<'a>,
    pub scheduled: DateTime<Utc>,
    pub outlook: Outlook,
}

impl Call<'_> {
    pub fn expected(&self) -> DateTime<Utc> {
        self.outlook.expected(self.scheduled)
    }
}

/// Getting on a bus and off it again.
#[derive(Debug, Clone, Copy)]
pub struct Ride<'a> {
    pub board: Call<'a>,
    pub alight: Call<'a>,
}

#[derive(Debug, Clone, Copy)]
pub enum Onward<'a> {
    /// The first ride already reaches the destination.
    None,
    /// The same bus carries on. Only ever used when this is confirmed.
    StayOnboard(Ride<'a>),
    ChangeBuses(Ride<'a>),
}

#[derive(Debug, Clone, Copy)]
pub struct Journey<'a> {
    pub first: Ride<'a>,
    pub onward: Onward<'a>,
}

impl Journey<'_> {
    fn arrival(&self) -> DateTime<Utc> {
        match &self.onward {
            Onward::None => self.first.alight.expected(),
            Onward::StayOnboard(ride) | Onward::ChangeBuses(ride) => ride.alight.expected(),
        }
    }
}

#[derive(Debug, Default)]
pub struct Plan<'a> {
    /// In order of boarding.
    pub journeys: Vec<Journey<'a>>,
    /// Buses still to come that MiWay has cancelled.
    pub canceled: Vec<Call<'a>>,
}

pub struct Planner<'a> {
    pub estimator: &'a Estimator<'a>,
    pub from: &'a [StopId],
    pub to: &'a [StopId],
}

impl<'a> Planner<'a> {
    /// Every journey that can still be started on the services of these dates.
    pub fn plan(&self, dates: impl IntoIterator<Item = NaiveDate>) -> Plan<'a> {
        let mut plan = Plan::default();
        for date in dates {
            for trip in self.estimator.schedule.trips_on(date) {
                self.add_journey(&mut plan, trip, date);
            }
        }
        plan.canceled.sort_by_key(|call| call.scheduled);
        plan.journeys
            .sort_by_key(|journey| journey.first.board.expected());
        drop_pointless(&mut plan.journeys);
        plan
    }

    fn add_journey(&self, plan: &mut Plan<'a>, trip: &'a Trip, date: NaiveDate) {
        let Some((board, alight)) = self.first_ride(trip) else {
            return;
        };
        let Some(board) = self.call(trip, date, board, Moment::Departure) else {
            return;
        };
        let now = self.estimator.now;
        if board.scheduled < now - LONGEST_DELAY || !board.outlook.is_upcoming(board.scheduled, now)
        {
            return;
        }
        if board.outlook == Outlook::Canceled {
            plan.canceled.push(board);
            return;
        }
        let Some(alight) = self.call(trip, date, alight, Moment::Arrival) else {
            return;
        };
        let first = Ride { board, alight };
        let onward = if self.to.contains(&alight.visit.stop_time.stop_id) {
            Some(Onward::None)
        } else {
            self.same_bus(&first)
                .map(Onward::StayOnboard)
                .or_else(|| self.next_bus(&first).map(Onward::ChangeBuses))
        };
        plan.journeys
            .extend(onward.map(|onward| Journey { first, onward }));
    }

    /// Where to get on and off a trip that starts the journey.
    fn first_ride(&self, trip: &Trip) -> Option<(usize, usize)> {
        let serves =
            |stops: &[StopId], index: usize| stops.contains(&trip.stop_times[index].stop_id);
        let last = trip.stop_times.len() - 1;
        let boards = |index: &usize| trip.stop_times[*index].can_board && serves(self.from, *index);

        // Straight there, if the destination comes after a boarding stop.
        let start = (0..last).find(boards)?;
        if let Some(end) = (start + 1..=last).find(|&index| serves(self.to, index)) {
            return Some(((start..end).rev().find(boards)?, end));
        }
        // Otherwise to Meadowvale, from the stop that is nearest to it.
        let ends_there = Some(&trip.stop_times[last].stop_id)
            == self.estimator.schedule.drop_off().map(|stop| &stop.id);
        ends_there.then_some(((start..last).rev().find(boards)?, last))
    }

    fn same_bus(&self, first: &Ride<'a>) -> Option<Ride<'a>> {
        let Visit {
            trip, service_date, ..
        } = first.alight.visit;
        let next = self
            .estimator
            .schedule
            .stay_onboard_for(trip, service_date)?;
        let mut ride = self.onward_ride(next, service_date)?;
        // It is one bus, so what delays the first ride delays the second.
        if let Outlook::Estimated(Estimate { time, .. }) = first.alight.outlook {
            for (call, moment) in [
                (&mut ride.board, Moment::Departure),
                (&mut ride.alight, Moment::Arrival),
            ] {
                if call.outlook == Outlook::ScheduleOnly
                    && let Some(estimate) = self.estimator.after_arrival(time, &call.visit, moment)
                {
                    call.outlook = Outlook::Estimated(estimate);
                }
            }
        }
        Some(ride)
    }

    fn next_bus(&self, first: &Ride<'a>) -> Option<Ride<'a>> {
        let date = first.alight.visit.service_date;
        let ready = first.alight.expected() + TIME_TO_CHANGE;
        self.estimator
            .schedule
            .trips_on(date)
            .filter_map(|trip| self.onward_ride(trip, date))
            .filter(|ride| (ready..=ready + LONGEST_CHANGE).contains(&ride.board.expected()))
            .min_by_key(|ride| ride.alight.expected())
    }

    /// From Meadowvale to the first stop of the destination.
    fn onward_ride(&self, trip: &'a Trip, date: NaiveDate) -> Option<Ride<'a>> {
        let starts_there = Some(&trip.stop_times.first()?.stop_id)
            == self.estimator.schedule.terminal().map(|stop| &stop.id);
        let end = trip
            .stop_times
            .iter()
            .position(|stop_time| self.to.contains(&stop_time.stop_id))
            .filter(|&end| starts_there && end > 0)?;
        let ride = Ride {
            board: self.call(trip, date, 0, Moment::Departure)?,
            alight: self.call(trip, date, end, Moment::Arrival)?,
        };
        let runs = |call: &Call<'_>| !matches!(call.outlook, Outlook::Canceled | Outlook::Passed);
        (runs(&ride.board) && runs(&ride.alight)).then_some(ride)
    }

    fn call(
        &self,
        trip: &'a Trip,
        date: NaiveDate,
        index: usize,
        moment: Moment,
    ) -> Option<Call<'a>> {
        let visit = Visit::new(trip, date, index)?;
        Some(Call {
            visit,
            scheduled: moment.scheduled(&visit),
            outlook: self.estimator.outlook(&visit, moment),
        })
    }
}

/// Drops journeys that leave earlier than another without arriving earlier.
/// Staying onboard is kept over a change, which can go wrong.
fn drop_pointless(journeys: &mut Vec<Journey<'_>>) {
    let changes = |journey: &Journey<'_>| matches!(journey.onward, Onward::ChangeBuses(_));
    let kept: Vec<bool> = journeys
        .iter()
        .enumerate()
        .map(|(index, journey)| {
            !journeys[index + 1..].iter().any(|later| {
                later.arrival() <= journey.arrival() && (changes(journey) || !changes(later))
            })
        })
        .collect();
    let mut kept = kept.into_iter();
    journeys.retain(|_| kept.next().unwrap_or(true));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{
        live::{StopPrediction, TripPrediction, TripRef},
        schedule::{Schedule, ScheduleData},
        test_route::{LIMITS, at, data},
    };

    const TODAY: &str = "2026-12-24";

    /// A prediction for every stop of a trip.
    fn predict(trip: &str, stops: [&str; 4], times: [&str; 4]) -> TripPrediction {
        TripPrediction {
            trip: TripRef {
                trip_id: trip.into(),
                service_date: Some(TODAY.parse().unwrap()),
            },
            canceled: false,
            updated_at: Some(at("12:04:50")),
            stops: stops
                .into_iter()
                .zip(times)
                .enumerate()
                .map(|(sequence, (stop, time))| StopPrediction {
                    sequence: Some(sequence as u32),
                    stop_id: Some(stop.into()),
                    arrival: Some(at(time)),
                    departure: Some(at(time)),
                    skipped: false,
                })
                .collect(),
        }
    }

    /// Plans at 12:05 and describes each journey in one line.
    fn plan(
        data: ScheduleData,
        from: &[&str],
        to: &[&str],
        predictions: &[TripPrediction],
    ) -> Vec<String> {
        let schedule = Schedule::new(data).unwrap();
        let estimator = Estimator {
            schedule: &schedule,
            buses: Vec::new(),
            predictions,
            limits: LIMITS,
            now: at("12:05:00"),
        };
        let ids = |stops: &[&str]| stops.iter().map(|&id| id.into()).collect::<Vec<StopId>>();
        let planner = Planner {
            estimator: &estimator,
            from: &ids(from),
            to: &ids(to),
        };
        let clock = |call: &Call<'_>| {
            format!(
                "{} {}",
                call.visit.stop_time.stop_id,
                (call.expected() - Duration::hours(5)).format("%H:%M")
            )
        };
        let ride = |ride: &Ride<'_>| {
            format!(
                "{} {} > {}",
                ride.board.visit.trip.id,
                clock(&ride.board),
                clock(&ride.alight)
            )
        };
        let plan = planner.plan([TODAY.parse().unwrap()]);
        plan.canceled
            .iter()
            .map(|call| format!("cancelled {}", clock(call)))
            .chain(plan.journeys.iter().map(|journey| {
                let first = ride(&journey.first);
                match &journey.onward {
                    Onward::None => first,
                    Onward::StayOnboard(next) => format!("{first}, stay, {}", ride(next)),
                    Onward::ChangeBuses(next) => format!("{first}, change, {}", ride(next)),
                }
            }))
            .collect()
    }

    #[test]
    fn stays_onboard_or_changes_as_the_block_says() {
        assert_eq!(
            plan(data(), &["B"], &["Y"], &[]),
            [
                "t1 B 12:10 > D 12:30, stay, t2 A 12:32 > Y 12:52",
                "t3 B 12:30 > D 12:50, change, t4 A 12:55 > Y 13:15",
            ]
        );
    }

    #[test]
    fn one_ride_is_enough_when_it_goes_there() {
        assert_eq!(
            plan(data(), &["B"], &["C"], &[]),
            ["t1 B 12:10 > C 12:20", "t3 B 12:30 > C 12:40"]
        );
        // Meadowvale is where the loop ends.
        assert_eq!(plan(data(), &["C"], &["D"], &[]).len(), 2);
    }

    #[test]
    fn a_place_can_have_several_stops() {
        // On at the last one before Meadowvale, off at the first one after.
        assert_eq!(
            plan(data(), &["B", "C"], &["X", "Y"], &[])[0],
            "t1 C 12:20 > D 12:30, stay, t2 A 12:32 > X 12:42"
        );
    }

    #[test]
    fn a_late_bus_is_late_on_both_branches() {
        let late = predict(
            "t1",
            ["A", "B", "C", "D"],
            ["12:03:00", "12:15:00", "12:26:00", "12:37:00"],
        );
        assert_eq!(
            plan(data(), &["B"], &["Y"], &[late])[0],
            "t1 B 12:15 > D 12:37, stay, t2 A 12:37 > Y 12:57"
        );
    }

    #[test]
    fn a_change_waits_for_a_bus_that_can_be_caught() {
        // Bus two now reaches Meadowvale a minute before t4 leaves.
        let mut data = data();
        data.trips[3].stop_times[0].arrival = "12:51:00".parse().unwrap();
        data.trips[3].stop_times[0].departure = "12:51:00".parse().unwrap();
        assert_eq!(plan(data, &["B"], &["Y"], &[]).len(), 1);
    }

    #[test]
    fn never_offers_a_cancelled_bus() {
        let cancel = |trip: &str| TripPrediction {
            canceled: true,
            ..predict(trip, ["A", "B", "C", "D"], ["12:00:00"; 4])
        };
        assert_eq!(
            plan(data(), &["B"], &["Y"], &[cancel("t1")]),
            [
                "cancelled B 12:10",
                "t3 B 12:30 > D 12:50, change, t4 A 12:55 > Y 13:15"
            ]
        );
        // The first ride runs but its continuation doesn't. Leaving on the
        // later bus then arrives just as soon.
        assert_eq!(
            plan(data(), &["B"], &["Y"], &[cancel("t2")]),
            ["t3 B 12:30 > D 12:50, change, t4 A 12:55 > Y 13:15"]
        );
    }

    #[test]
    fn leaves_out_buses_that_have_gone() {
        let early = predict(
            "t1",
            ["A", "B", "C", "D"],
            ["11:58:00", "12:03:00", "12:14:00", "12:24:00"],
        );
        let plan = plan(data(), &["B"], &["Y"], &[early]);
        assert_eq!(plan.len(), 1, "{plan:?}");
        assert!(plan[0].starts_with("t3"));
    }
}
