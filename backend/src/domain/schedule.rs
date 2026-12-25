//! The Route 90 schedule and the questions we can ask of it.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::Arc,
};

use chrono::{DateTime, Days, Duration, NaiveDate, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::{
    calendar::Calendar,
    geometry::RoutePath,
    ids::{BlockId, RouteId, ServiceId, ShapeId, StopId, TripId},
    service_time::{ServiceTime, toronto_date},
};

/// The schedule as plain data. This is also the format of the shipped file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduleData {
    /// Identifies the MiWay file this came from, to detect a newer one.
    pub etag: Option<String>,
    pub route: Route,
    pub calendar: Calendar,
    pub stops: Vec<Stop>,
    pub shapes: BTreeMap<ShapeId, Vec<Point>>,
    pub trips: Vec<Trip>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    pub id: RouteId,
    pub short_name: String,
    pub long_name: String,
}

/// Latitude, then longitude.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point(pub f64, pub f64);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stop {
    pub id: StopId,
    pub name: String,
    pub position: Point,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Branch {
    Terragar,
    Copenhagen,
    /// A headsign we don't recognise. It is shown as it is, never guessed.
    Other,
}

impl Branch {
    pub fn from_headsign(headsign: &str) -> Self {
        let headsign = headsign.to_lowercase();
        match (
            headsign.contains("terragar"),
            headsign.contains("copenhagen"),
        ) {
            (true, false) => Self::Terragar,
            (false, true) => Self::Copenhagen,
            _ => Self::Other,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trip {
    pub id: TripId,
    pub service_id: ServiceId,
    pub headsign: String,
    pub branch: Branch,
    pub block_id: Option<BlockId>,
    pub shape_id: Option<ShapeId>,
    /// In travel order.
    pub stop_times: Vec<StopTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StopTime {
    pub stop_id: StopId,
    pub sequence: u32,
    pub arrival: ServiceTime,
    pub departure: ServiceTime,
    pub can_board: bool,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ScheduleError {
    #[error("the schedule has no Route 90 trips")]
    NoTrips,
    #[error("the schedule has no trips for the {0:?} branch")]
    MissingBranch(Branch),
    #[error("the schedule's first date is after its last date")]
    InvalidDates,
    #[error("trip {0} appears more than once")]
    DuplicateTrip(TripId),
    #[error("trip {0} has fewer than two stops")]
    TooFewStops(TripId),
    #[error("trip {trip} uses unknown stop {stop}")]
    UnknownStop { trip: TripId, stop: StopId },
    #[error("trip {0} has stops or times out of order")]
    OutOfOrder(TripId),
    #[error("trip {trip} uses service {service}, which has no dates")]
    UnknownService { trip: TripId, service: ServiceId },
}

/// Where a stop appears: positions in `trips` and in that trip's `stop_times`.
#[derive(Debug, Clone, Copy)]
struct Call {
    trip: usize,
    stop_time: usize,
}

/// A schedule that has passed its checks. The fields are private and `new` is
/// the only way in, so the rest of the code never meets an invalid one.
#[derive(Debug)]
pub struct Schedule {
    data: ScheduleData,
    stop_index: HashMap<StopId, usize>,
    trip_index: HashMap<TripId, usize>,
    boardings: HashMap<StopId, Vec<Call>>,
    /// The trips of each vehicle block, earliest first.
    blocks: HashMap<BlockId, Vec<usize>>,
    /// One per trip. `None` if its stops could not be placed on its line.
    layouts: Vec<Option<Arc<Layout>>>,
    terminal: Option<StopId>,
    drop_off: Option<StopId>,
}

/// A trip's route line with its stops placed along it. Trips that call at the
/// same stops share one.
#[derive(Debug)]
pub struct Layout {
    pub path: RoutePath,
    /// Metres from the start, one for each of the trip's stop times.
    pub stops: Vec<f64>,
}

/// One trip, on one date, at one of its stops. It borrows from the schedule
/// and copies nothing; `'a` stops it from outliving the schedule it points
/// into.
#[derive(Debug, Clone, Copy)]
pub struct Visit<'a> {
    pub trip: &'a Trip,
    pub service_date: NaiveDate,
    pub stop_time: &'a StopTime,
    /// The position of `stop_time` in the trip.
    pub index: usize,
}

impl<'a> Visit<'a> {
    pub fn new(trip: &'a Trip, service_date: NaiveDate, index: usize) -> Option<Self> {
        Some(Self {
            trip,
            service_date,
            stop_time: trip.stop_times.get(index)?,
            index,
        })
    }

    pub fn first(trip: &'a Trip, service_date: NaiveDate) -> Option<Self> {
        Self::new(trip, service_date, 0)
    }

    pub fn last(trip: &'a Trip, service_date: NaiveDate) -> Option<Self> {
        Self::new(trip, service_date, trip.stop_times.len().checked_sub(1)?)
    }

    pub fn arrival(&self) -> DateTime<Tz> {
        self.stop_time.arrival.on(self.service_date)
    }

    pub fn departure(&self) -> DateTime<Tz> {
        self.stop_time.departure.on(self.service_date)
    }
}

/// How far a stop may lie from its trip's route line. The real ones are within
/// 43 m.
const STOP_REACH: f64 = 80.0;

/// A longer pause at Meadowvale may mean that the bus goes out of service.
const LONGEST_LAYOVER: Duration = Duration::minutes(30);

impl Schedule {
    pub fn new(data: ScheduleData) -> Result<Self, ScheduleError> {
        if data.trips.is_empty() {
            return Err(ScheduleError::NoTrips);
        }
        if data.calendar.valid_from > data.calendar.valid_to {
            return Err(ScheduleError::InvalidDates);
        }
        for branch in [Branch::Terragar, Branch::Copenhagen] {
            if !data.trips.iter().any(|trip| trip.branch == branch) {
                return Err(ScheduleError::MissingBranch(branch));
            }
        }

        let stop_index: HashMap<_, _> = data
            .stops
            .iter()
            .enumerate()
            .map(|(index, stop)| (stop.id.clone(), index))
            .collect();
        let mut trip_index = HashMap::new();
        let mut boardings: HashMap<StopId, Vec<Call>> = HashMap::new();

        for (index, trip) in data.trips.iter().enumerate() {
            check_trip(trip, &stop_index, &data.calendar)?;
            if trip_index.insert(trip.id.clone(), index).is_some() {
                return Err(ScheduleError::DuplicateTrip(trip.id.clone()));
            }
            // Nobody boards at the last stop, whatever the feed says.
            for (position, stop_time) in trip.stop_times[..trip.stop_times.len() - 1]
                .iter()
                .enumerate()
                .filter(|(_, stop_time)| stop_time.can_board)
            {
                boardings
                    .entry(stop_time.stop_id.clone())
                    .or_default()
                    .push(Call {
                        trip: index,
                        stop_time: position,
                    });
            }
        }

        // Where most trips begin and end, which for Route 90 is Meadowvale.
        let terminal = most_common(data.trips.iter().filter_map(|t| t.stop_times.first()));
        let drop_off = most_common(data.trips.iter().filter_map(|t| t.stop_times.last()));

        let mut blocks: HashMap<BlockId, Vec<usize>> = HashMap::new();
        for (index, trip) in data.trips.iter().enumerate() {
            if let Some(block) = &trip.block_id {
                blocks.entry(block.clone()).or_default().push(index);
            }
        }
        for trips in blocks.values_mut() {
            trips.sort_by_key(|&index| data.trips[index].stop_times[0].departure);
        }

        let layouts = lay_out(&data, &stop_index);

        Ok(Self {
            data,
            stop_index,
            trip_index,
            boardings,
            blocks,
            layouts,
            terminal,
            drop_off,
        })
    }

    pub fn data(&self) -> &ScheduleData {
        &self.data
    }

    pub fn stop(&self, id: &StopId) -> Option<&Stop> {
        self.stop_index
            .get(id)
            .map(|&index| &self.data.stops[index])
    }

    pub fn trip(&self, id: &TripId) -> Option<&Trip> {
        self.trip_index
            .get(id)
            .map(|&index| &self.data.trips[index])
    }

    /// Meadowvale Town Centre, where both loops begin.
    pub fn terminal(&self) -> Option<&Stop> {
        self.stop(self.terminal.as_ref()?)
    }

    /// Where both loops end, a few steps from where they begin.
    pub fn drop_off(&self) -> Option<&Stop> {
        self.stop(self.drop_off.as_ref()?)
    }

    pub fn layout(&self, trip: &TripId) -> Option<&Layout> {
        self.layouts.get(*self.trip_index.get(trip)?)?.as_deref()
    }

    /// Every trip that runs on a date.
    pub fn trips_on(&self, date: NaiveDate) -> impl Iterator<Item = &Trip> {
        self.data
            .trips
            .iter()
            .filter(move |trip| self.data.calendar.runs_on(&trip.service_id, date))
    }

    /// The same bus's trip after this one.
    pub fn next_in_block(&self, trip: &Trip, date: NaiveDate) -> Option<&Trip> {
        self.block_on(trip, date)
            .skip_while(|other| other.id != trip.id)
            .nth(1)
    }

    /// The same bus's trip before this one.
    pub fn previous_in_block(&self, trip: &Trip, date: NaiveDate) -> Option<&Trip> {
        self.block_on(trip, date)
            .take_while(|other| other.id != trip.id)
            .last()
    }

    fn block_on(&self, trip: &Trip, date: NaiveDate) -> impl Iterator<Item = &Trip> {
        trip.block_id
            .as_ref()
            .and_then(|block| self.blocks.get(block))
            .into_iter()
            .flatten()
            .map(|&index| &self.data.trips[index])
            .filter(move |other| self.data.calendar.runs_on(&other.service_id, date))
    }

    /// Whether a bus ends one trip at Meadowvale and soon starts the other
    /// there. Both must be neighbours in a block.
    pub fn turns_around(&self, first: &Trip, second: &Trip) -> bool {
        let (Some(end), Some(start)) = (first.stop_times.last(), second.stop_times.first()) else {
            return false;
        };
        let layover = start.departure.since(end.arrival);
        Some(&end.stop_id) == self.drop_off.as_ref()
            && Some(&start.stop_id) == self.terminal.as_ref()
            && (Duration::zero()..=LONGEST_LAYOVER).contains(&layover)
    }

    /// The trip on the other branch that passengers can stay onboard for.
    /// `None` means that this is not confirmed, so it must never be promised.
    pub fn stay_onboard_for(&self, trip: &Trip, date: NaiveDate) -> Option<&Trip> {
        self.next_in_block(trip, date).filter(|next| {
            matches!(
                (trip.branch, next.branch),
                (Branch::Terragar, Branch::Copenhagen) | (Branch::Copenhagen, Branch::Terragar)
            ) && self.turns_around(trip, next)
        })
    }

    /// Whether any bus is scheduled to be on the road at this moment.
    pub fn in_service(&self, now: DateTime<Utc>) -> bool {
        let today = toronto_date(now);
        today
            .pred_opt()
            .into_iter()
            .chain([today])
            .filter(|date| self.data.calendar.covers(*date))
            .any(|date| {
                self.data.trips.iter().any(|trip| {
                    self.data.calendar.runs_on(&trip.service_id, date)
                        && trip
                            .stop_times
                            .first()
                            .is_some_and(|first| first.departure.on(date) <= now)
                        && trip
                            .stop_times
                            .last()
                            .is_some_and(|last| last.arrival.on(date) >= now)
                })
            })
    }

    /// All departures from a stop for one service date, earliest first.
    pub fn departures_on(&self, stop: &StopId, date: NaiveDate) -> Vec<Visit<'_>> {
        // Also keeps extreme dates away from the date arithmetic below.
        if !self.data.calendar.covers(date) {
            return Vec::new();
        }
        let mut departures: Vec<_> = self
            .calls(stop)
            .filter_map(|call| Visit::new(&self.data.trips[call.trip], date, call.stop_time))
            .filter(|visit| self.data.calendar.runs_on(&visit.trip.service_id, date))
            .collect();
        departures.sort_by(|a, b| {
            (a.stop_time.departure, &a.trip.id).cmp(&(b.stop_time.departure, &b.trip.id))
        });
        departures
    }

    /// Departures from a moment until the end of today's service. Yesterday's
    /// service is included because it can run past midnight.
    pub fn departures_since(
        &self,
        stop: &StopId,
        since: DateTime<Utc>,
        today: NaiveDate,
    ) -> Vec<Visit<'_>> {
        let mut departures: Vec<_> = today
            .checked_sub_days(Days::new(1))
            .into_iter()
            .chain([today])
            .flat_map(|date| self.departures_on(stop, date))
            .filter(|visit| visit.departure() >= since)
            .collect();
        departures.sort_by_key(Visit::departure);
        departures
    }

    /// The first date on or after `from` with a departure from this stop.
    pub fn next_departure_date(&self, stop: &StopId, from: NaiveDate) -> Option<NaiveDate> {
        // Many trips share a service, so look at each service only once.
        let services: HashSet<_> = self
            .calls(stop)
            .map(|call| &self.data.trips[call.trip].service_id)
            .collect();
        self.data.calendar.first_date(services.into_iter(), from)
    }

    fn calls(&self, stop: &StopId) -> impl Iterator<Item = Call> {
        self.boardings.get(stop).into_iter().flatten().copied()
    }
}

fn most_common<'a>(stop_times: impl Iterator<Item = &'a StopTime>) -> Option<StopId> {
    let mut counts: BTreeMap<&StopId, usize> = BTreeMap::new();
    for stop_time in stop_times {
        *counts.entry(&stop_time.stop_id).or_default() += 1;
    }
    counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(id, _)| id.clone())
}

/// Places every trip's stops on its line. A trip that doesn't fit only loses
/// its position estimates, so it is not an error.
fn lay_out(data: &ScheduleData, stops: &HashMap<StopId, usize>) -> Vec<Option<Arc<Layout>>> {
    // Nearly 200 trips use fewer than ten different lists of stops.
    let mut known: HashMap<(&ShapeId, Vec<usize>), Option<Arc<Layout>>> = HashMap::new();
    data.trips
        .iter()
        .map(|trip| {
            let shape = trip.shape_id.as_ref()?;
            let calls: Vec<usize> = trip
                .stop_times
                .iter()
                .filter_map(|stop_time| stops.get(&stop_time.stop_id).copied())
                .collect();
            known
                .entry((shape, calls))
                .or_insert_with_key(|(shape, calls)| {
                    let path = RoutePath::new(data.shapes.get(*shape)?)?;
                    let positions: Vec<_> = calls.iter().map(|&i| data.stops[i].position).collect();
                    let stops = path.place_in_order(&positions, STOP_REACH)?;
                    Some(Arc::new(Layout { path, stops }))
                })
                .clone()
        })
        .collect()
}

fn check_trip(
    trip: &Trip,
    stops: &HashMap<StopId, usize>,
    calendar: &Calendar,
) -> Result<(), ScheduleError> {
    if trip.stop_times.len() < 2 {
        return Err(ScheduleError::TooFewStops(trip.id.clone()));
    }
    if let Some(unknown) = trip
        .stop_times
        .iter()
        .find(|stop_time| !stops.contains_key(&stop_time.stop_id))
    {
        return Err(ScheduleError::UnknownStop {
            trip: trip.id.clone(),
            stop: unknown.stop_id.clone(),
        });
    }
    // Several stops can share a time, because MiWay rounds to the minute.
    let in_order = trip.stop_times.iter().all(|st| st.arrival <= st.departure)
        && trip.stop_times.windows(2).all(|pair| {
            pair[0].sequence < pair[1].sequence && pair[0].departure <= pair[1].arrival
        });
    if !in_order {
        return Err(ScheduleError::OutOfOrder(trip.id.clone()));
    }
    if calendar
        .services
        .get(&trip.service_id)
        .is_none_or(|dates| dates.is_empty())
    {
        return Err(ScheduleError::UnknownService {
            trip: trip.id.clone(),
            service: trip.service_id.clone(),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }

    fn trip(id: &str, service: &str, branch: Branch, stops: &[(&str, &str)]) -> Trip {
        Trip {
            id: id.into(),
            service_id: service.into(),
            headsign: format!("{branch:?}"),
            branch,
            block_id: None,
            shape_id: None,
            stop_times: stops
                .iter()
                .enumerate()
                .map(|(index, (stop, time))| StopTime {
                    stop_id: (*stop).into(),
                    sequence: index as u32 + 1,
                    arrival: time.parse().unwrap(),
                    departure: time.parse().unwrap(),
                    can_board: true,
                })
                .collect(),
        }
    }

    /// Weekday service on Thu 24 and Mon 28 December, with a late trip that
    /// crosses midnight. The schedule covers 21 to 31 December.
    fn data() -> ScheduleData {
        ScheduleData {
            etag: None,
            route: Route {
                id: "90".into(),
                short_name: "90".into(),
                long_name: "Loop".into(),
            },
            calendar: Calendar {
                valid_from: date("2026-12-21"),
                valid_to: date("2026-12-31"),
                services: [(
                    "weekday".into(),
                    [date("2026-12-24"), date("2026-12-28")].into(),
                )]
                .into(),
            },
            stops: ["start", "middle", "end"]
                .map(|id| Stop {
                    id: id.into(),
                    name: id.to_owned(),
                    position: Point(43.5, -79.7),
                })
                .into(),
            shapes: BTreeMap::new(),
            trips: vec![
                trip(
                    "late",
                    "weekday",
                    Branch::Copenhagen,
                    &[
                        ("start", "23:50:00"),
                        ("middle", "24:10:00"),
                        ("end", "24:20:00"),
                    ],
                ),
                trip(
                    "early",
                    "weekday",
                    Branch::Terragar,
                    &[
                        ("start", "07:00:00"),
                        ("middle", "07:10:00"),
                        ("end", "07:20:00"),
                    ],
                ),
            ],
        }
    }

    fn ids(departures: &[Visit<'_>]) -> Vec<String> {
        departures.iter().map(|d| d.trip.id.to_string()).collect()
    }

    #[test]
    fn lists_departures_in_time_order() {
        let schedule = Schedule::new(data()).unwrap();
        let departures = schedule.departures_on(&"start".into(), date("2026-12-24"));
        assert_eq!(ids(&departures), ["early", "late"]);
        assert_eq!(
            departures[0].departure().to_rfc3339(),
            "2026-12-24T07:00:00-05:00"
        );
    }

    #[test]
    fn has_no_departures_without_service_or_from_a_last_stop() {
        let schedule = Schedule::new(data()).unwrap();
        for (stop, day) in [
            ("start", "2026-12-25"),
            ("start", "2027-06-01"),
            ("start", "+262142-12-31"),
            ("end", "2026-12-24"),
            ("unknown", "2026-12-24"),
        ] {
            assert!(
                schedule.departures_on(&stop.into(), date(day)).is_empty(),
                "{stop} on {day}"
            );
        }
    }

    #[test]
    fn departures_include_yesterdays_service_after_midnight() {
        let schedule = Schedule::new(data()).unwrap();
        let since = |time: &str, today: &str| {
            let time = time.parse().unwrap();
            ids(&schedule.departures_since(&"middle".into(), time, date(today)))
        };
        let (thursday, friday) = ("2026-12-24", "2026-12-25");
        assert_eq!(
            since("2026-12-24T07:10:00-05:00", thursday),
            ["early", "late"]
        );
        assert_eq!(since("2026-12-24T07:10:01-05:00", thursday), ["late"]);
        assert_eq!(since("2026-12-25T00:05:00-05:00", friday), ["late"]);
        assert!(since("2026-12-25T00:11:00-05:00", friday).is_empty());
        // Looking back over midnight must not lose the new day's service.
        assert_eq!(
            since("2026-12-27T23:10:00-05:00", "2026-12-28"),
            ["early", "late"]
        );
    }

    #[test]
    fn knows_the_terminal_and_when_buses_are_out() {
        let schedule = Schedule::new(data()).unwrap();
        assert_eq!(schedule.terminal().unwrap().id, "start".into());
        for (time, expected) in [
            ("2026-12-24T06:59:59-05:00", false),
            ("2026-12-24T07:10:00-05:00", true),
            ("2026-12-24T12:00:00-05:00", false),
            ("2026-12-25T00:15:00-05:00", true),
            ("2026-12-25T07:10:00-05:00", false),
        ] {
            assert_eq!(
                schedule.in_service(time.parse().unwrap()),
                expected,
                "{time}"
            );
        }
    }

    #[test]
    fn finds_the_next_date_with_service() {
        let schedule = Schedule::new(data()).unwrap();
        let next = |from| schedule.next_departure_date(&"start".into(), date(from));
        assert_eq!(next("2026-12-24"), Some(date("2026-12-24")));
        assert_eq!(next("2026-12-25"), Some(date("2026-12-28")));
        assert_eq!(next("2026-12-29"), None);
    }

    /// Whether passengers can stay onboard from a first trip, which reaches
    /// "end" at 07:20, to a second one that leaves then.
    fn stays_onboard(change: fn(&mut ScheduleData)) -> bool {
        let in_block = |mut trip: Trip| {
            trip.block_id = Some("b".into());
            trip
        };
        let mut data = data();
        // Listed out of order, as in a real feed.
        data.trips.extend([
            in_block(trip(
                "second",
                "weekday",
                Branch::Copenhagen,
                &[("start", "07:20:00"), ("end", "07:40:00")],
            )),
            in_block(trip(
                "first",
                "weekday",
                Branch::Terragar,
                &[("start", "07:00:00"), ("end", "07:20:00")],
            )),
        ]);
        change(&mut data);
        let schedule = Schedule::new(data).unwrap();
        let first = schedule.trip(&"first".into()).unwrap();
        schedule
            .stay_onboard_for(first, date("2026-12-24"))
            .is_some()
    }

    #[test]
    fn promises_the_same_bus_only_when_confirmed() {
        assert!(stays_onboard(|_| {}));
        type Change = fn(&mut ScheduleData);
        let doubts: [(&str, Change); 7] = [
            ("another bus", |d| {
                d.trips[2].block_id = Some("other".into())
            }),
            ("no block", |d| d.trips[2].block_id = None),
            ("same branch", |d| d.trips[2].branch = Branch::Terragar),
            ("unknown branch", |d| d.trips[2].branch = Branch::Other),
            ("leaves before it arrives", |d| {
                d.trips[2].stop_times[0] = StopTime {
                    departure: "07:19:00".parse().unwrap(),
                    arrival: "07:19:00".parse().unwrap(),
                    ..d.trips[2].stop_times[0].clone()
                }
            }),
            ("long pause", |d| {
                for stop_time in &mut d.trips[2].stop_times {
                    stop_time.arrival = "07:51:00".parse().unwrap();
                    stop_time.departure = stop_time.arrival;
                }
            }),
            ("starts elsewhere", |d| {
                d.trips[2].stop_times[0].stop_id = "middle".into()
            }),
        ];
        for (name, doubt) in doubts {
            assert!(!stays_onboard(doubt), "{name}");
        }
    }

    #[test]
    fn places_every_stop_of_the_shipped_schedule() {
        let data = serde_json::from_str(include_str!("../../data/route90.json")).unwrap();
        let schedule = Schedule::new(data).unwrap();
        for trip in &schedule.data().trips {
            let layout = schedule.layout(&trip.id).expect("a layout");
            assert_eq!(layout.stops.len(), trip.stop_times.len());
            assert!(layout.stops.is_sorted(), "trip {}", trip.id);
            // The loops begin and end at Meadowvale, so nearly the whole line
            // must be used.
            let used = layout.stops[layout.stops.len() - 1] - layout.stops[0];
            assert!(used > 6_000.0, "trip {} uses {used} m", trip.id);
        }
    }

    #[test]
    fn recognises_branches_without_guessing() {
        for (headsign, branch) in [
            ("90 W Terragar To Meadowvale", Branch::Terragar),
            ("90 E COPENHAGEN To Meadowvale", Branch::Copenhagen),
            ("90 Terragar-Copenhagen", Branch::Other),
            ("", Branch::Other),
        ] {
            assert_eq!(Branch::from_headsign(headsign), branch, "{headsign}");
        }
    }

    #[test]
    fn rejects_unusable_schedules() {
        // Each case breaks one thing in an otherwise valid schedule.
        let error = |change: fn(&mut ScheduleData)| {
            let mut data = data();
            change(&mut data);
            Schedule::new(data).unwrap_err()
        };
        assert_eq!(error(|d| d.trips.clear()), ScheduleError::NoTrips);
        assert_eq!(
            error(|d| d.trips.truncate(1)),
            ScheduleError::MissingBranch(Branch::Terragar)
        );
        assert_eq!(
            error(|d| d.calendar.valid_from = date("2027-01-01")),
            ScheduleError::InvalidDates
        );
        assert_eq!(
            error(|d| d.trips[1].id = "late".into()),
            ScheduleError::DuplicateTrip("late".into())
        );
        assert_eq!(
            error(|d| d.trips[0].stop_times.truncate(1)),
            ScheduleError::TooFewStops("late".into())
        );
        assert_eq!(
            error(|d| d.stops.truncate(2)),
            ScheduleError::UnknownStop {
                trip: "late".into(),
                stop: "end".into()
            }
        );
        assert_eq!(
            error(|d| d.trips[0].stop_times.swap(0, 1)),
            ScheduleError::OutOfOrder("late".into())
        );
        assert_eq!(
            error(|d| d.calendar.services.clear()),
            ScheduleError::UnknownService {
                trip: "late".into(),
                service: "weekday".into()
            }
        );
    }
}
