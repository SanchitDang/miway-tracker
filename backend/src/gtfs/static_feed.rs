//! Extracts Route 90 from MiWay's static GTFS zip.
//!
//! Unzipped, the files take about 98 MB, nearly all of it in `stop_times.txt`.
//! They are read one row at a time so that only Route 90 is kept in memory.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    io::{Read, Seek},
};

use chrono::{Datelike, NaiveDate};
use csv::{ByteRecord, Reader, ReaderBuilder, Trim};
use serde::{Deserialize, de::DeserializeOwned};
use thiserror::Error;
use zip::{ZipArchive, result::ZipError};

use crate::domain::{
    calendar::Calendar,
    ids::{ServiceId, ShapeId, StopId, TripId},
    schedule::{Branch, Point, Route, ScheduleData, Stop, StopTime, Trip},
    service_time::InvalidServiceTime,
};

const ROUTE_SHORT_NAME: &str = "90";

#[derive(Debug, Error)]
pub enum GtfsError {
    #[error("cannot read the zip file: {0}")]
    Zip(#[from] ZipError),
    #[error("cannot read {file}: {source}")]
    Csv {
        file: &'static str,
        source: csv::Error,
    },
    #[error("{file} has no {column} column")]
    MissingColumn {
        file: &'static str,
        column: &'static str,
    },
    #[error("expected one route named 90, found {0}")]
    RouteCount(usize),
    #[error("the feed has neither calendar.txt nor calendar_dates.txt, or they list no dates")]
    NoCalendar,
    #[error("{0:?} is not a date such as 20261224")]
    InvalidDate(String),
    #[error("unknown exception_type {0}")]
    UnknownException(u8),
    #[error("trip {trip}: {source}")]
    InvalidTime {
        trip: TripId,
        source: InvalidServiceTime,
    },
}

#[derive(Deserialize)]
struct RouteRow {
    route_id: String,
    route_short_name: String,
    #[serde(default)]
    route_long_name: String,
}

#[derive(Deserialize)]
struct TripRow {
    route_id: String,
    service_id: String,
    trip_id: String,
    #[serde(default)]
    trip_headsign: String,
    block_id: Option<String>,
    shape_id: Option<String>,
}

#[derive(Deserialize)]
struct StopTimeRow {
    trip_id: String,
    arrival_time: String,
    departure_time: String,
    stop_id: String,
    stop_sequence: u32,
    pickup_type: Option<u8>,
}

#[derive(Deserialize)]
struct StopRow {
    stop_id: String,
    stop_name: String,
    stop_lat: f64,
    stop_lon: f64,
}

#[derive(Deserialize)]
struct ShapeRow {
    shape_id: String,
    shape_pt_lat: f64,
    shape_pt_lon: f64,
    shape_pt_sequence: u32,
}

#[derive(Deserialize)]
struct CalendarRow {
    service_id: String,
    monday: u8,
    tuesday: u8,
    wednesday: u8,
    thursday: u8,
    friday: u8,
    saturday: u8,
    sunday: u8,
    start_date: String,
    end_date: String,
}

#[derive(Deserialize)]
struct CalendarDateRow {
    service_id: String,
    date: String,
    exception_type: u8,
}

/// `impl Read + Seek` accepts a file, or bytes in memory as used by the tests.
pub fn extract(source: impl Read + Seek, etag: Option<String>) -> Result<ScheduleData, GtfsError> {
    let mut zip = ZipArchive::new(source)?;

    let route = read_route(&mut zip)?;
    let mut service_dates = read_service_dates(&mut zip)?;
    let (Some(valid_from), Some(valid_to)) = (
        service_dates.values().flatten().min().copied(),
        service_dates.values().flatten().max().copied(),
    ) else {
        return Err(GtfsError::NoCalendar);
    };

    let mut trip_rows: Vec<TripRow> = Vec::new();
    for_each(&mut zip, "trips.txt", |row: TripRow| {
        // A trip whose service has no dates left never runs.
        let runs = service_dates
            .get(row.service_id.as_str())
            .is_some_and(|dates| !dates.is_empty());
        if row.route_id == route.id.as_str() && runs {
            trip_rows.push(row);
        }
        Ok(())
    })?;

    let mut stop_times = read_stop_times(&mut zip, &trip_rows)?;
    let stop_ids: HashSet<&str> = stop_times
        .values()
        .flatten()
        .map(|stop_time| stop_time.stop_id.as_str())
        .collect();
    let stops = read_stops(&mut zip, &stop_ids)?;
    let shapes = read_shapes(&mut zip, &trip_rows)?;

    let used: HashSet<&str> = trip_rows
        .iter()
        .map(|row| row.service_id.as_str())
        .collect();
    service_dates.retain(|service, _| used.contains(service.as_str()));
    let calendar = Calendar {
        valid_from,
        valid_to,
        services: service_dates
            .into_iter()
            .map(|(service, dates)| (ServiceId::from(service), dates))
            .collect(),
    };

    let mut trips: Vec<Trip> = trip_rows
        .into_iter()
        .map(|row| {
            let shape_id = non_empty(row.shape_id).map(ShapeId::from);
            if !shape_id.as_ref().is_some_and(|id| shapes.contains_key(id)) {
                tracing::warn!(trip = row.trip_id, "trip has no route shape");
            }
            Trip {
                stop_times: stop_times.remove(row.trip_id.as_str()).unwrap_or_default(),
                id: row.trip_id.into(),
                service_id: row.service_id.into(),
                branch: Branch::from_headsign(&row.trip_headsign),
                headsign: row.trip_headsign,
                block_id: non_empty(row.block_id).map(Into::into),
                shape_id: shape_id.filter(|id| shapes.contains_key(id)),
            }
        })
        .collect();
    // A fixed order keeps the generated file the same when nothing changed.
    trips.sort_by(|a, b| a.id.cmp(&b.id));

    Ok(ScheduleData {
        etag,
        route,
        calendar,
        stops,
        shapes,
        trips,
    })
}

fn read_route<R: Read + Seek>(zip: &mut ZipArchive<R>) -> Result<Route, GtfsError> {
    let mut routes = Vec::new();
    for_each(zip, "routes.txt", |row: RouteRow| {
        if row.route_short_name == ROUTE_SHORT_NAME {
            routes.push(Route {
                id: row.route_id.into(),
                short_name: row.route_short_name,
                long_name: row.route_long_name,
            });
        }
        Ok(())
    })?;
    let count = routes.len();
    match routes.pop() {
        Some(route) if count == 1 => Ok(route),
        _ => Err(GtfsError::RouteCount(count)),
    }
}

/// Works out the exact dates of every service: the weekly pattern from
/// `calendar.txt`, then the changes in `calendar_dates.txt`. GTFS allows either
/// file to be missing, and MiWay publishes only the second.
fn read_service_dates<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
) -> Result<BTreeMap<String, BTreeSet<NaiveDate>>, GtfsError> {
    let mut services: BTreeMap<String, BTreeSet<NaiveDate>> = BTreeMap::new();

    if has_file(zip, "calendar.txt") {
        for_each(zip, "calendar.txt", |row: CalendarRow| {
            let week = [
                row.monday,
                row.tuesday,
                row.wednesday,
                row.thursday,
                row.friday,
                row.saturday,
                row.sunday,
            ];
            let end = parse_date(&row.end_date)?;
            let dates = parse_date(&row.start_date)?
                .iter_days()
                .take_while(|date| *date <= end)
                .filter(|date| week[date.weekday().num_days_from_monday() as usize] == 1);
            services.entry(row.service_id).or_default().extend(dates);
            Ok(())
        })?;
    }

    if has_file(zip, "calendar_dates.txt") {
        for_each(zip, "calendar_dates.txt", |row: CalendarDateRow| {
            let date = parse_date(&row.date)?;
            let dates = services.entry(row.service_id).or_default();
            match row.exception_type {
                1 => dates.insert(date),
                2 => dates.remove(&date),
                other => return Err(GtfsError::UnknownException(other)),
            };
            Ok(())
        })?;
    }
    Ok(services)
}

fn read_stop_times<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    trips: &[TripRow],
) -> Result<HashMap<String, Vec<StopTime>>, GtfsError> {
    const FILE: &str = "stop_times.txt";
    let csv_error = |source| GtfsError::Csv { file: FILE, source };
    let wanted: HashSet<&[u8]> = trips.iter().map(|trip| trip.trip_id.as_bytes()).collect();

    let mut reader = open(zip, FILE)?;
    let headers = reader.byte_headers().map_err(csv_error)?.clone();
    let trip_column =
        headers
            .iter()
            .position(|name| name == b"trip_id")
            .ok_or(GtfsError::MissingColumn {
                file: FILE,
                column: "trip_id",
            })?;

    // Over a million rows belong to other routes. Reusing one record and
    // checking the raw trip ID first avoids allocating memory for them.
    let mut stop_times: HashMap<String, Vec<StopTime>> = HashMap::new();
    let mut record = ByteRecord::new();
    while reader.read_byte_record(&mut record).map_err(csv_error)? {
        if !record
            .get(trip_column)
            .is_some_and(|id| wanted.contains(id))
        {
            continue;
        }
        let row: StopTimeRow = record.deserialize(Some(&headers)).map_err(csv_error)?;
        let time = |text: &str| {
            text.parse().map_err(|source| GtfsError::InvalidTime {
                trip: row.trip_id.as_str().into(),
                source,
            })
        };
        let stop_time = StopTime {
            arrival: time(&row.arrival_time)?,
            departure: time(&row.departure_time)?,
            stop_id: row.stop_id.into(),
            sequence: row.stop_sequence,
            // 1 means no pickup. Blank means normal pickup.
            can_board: row.pickup_type != Some(1),
        };
        stop_times.entry(row.trip_id).or_default().push(stop_time);
    }
    for times in stop_times.values_mut() {
        times.sort_by_key(|stop_time| stop_time.sequence);
    }
    Ok(stop_times)
}

fn read_stops<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    wanted: &HashSet<&str>,
) -> Result<Vec<Stop>, GtfsError> {
    // Station entries may have blank coordinates, so filter before converting.
    let mut stops = Vec::new();
    for_each_matching(zip, "stops.txt", "stop_id", wanted, |row: StopRow| {
        stops.push(Stop {
            id: StopId::from(row.stop_id),
            name: row.stop_name,
            position: Point(row.stop_lat, row.stop_lon),
        });
        Ok(())
    })?;
    stops.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(stops)
}

fn read_shapes<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    trips: &[TripRow],
) -> Result<BTreeMap<ShapeId, Vec<Point>>, GtfsError> {
    // GTFS allows a feed without shapes. The map then has no route lines.
    if !has_file(zip, "shapes.txt") {
        return Ok(BTreeMap::new());
    }
    let wanted: HashSet<&str> = trips
        .iter()
        .filter_map(|trip| trip.shape_id.as_deref())
        .collect();
    let mut points: BTreeMap<ShapeId, Vec<(u32, Point)>> = BTreeMap::new();
    for_each_matching(zip, "shapes.txt", "shape_id", &wanted, |row: ShapeRow| {
        points.entry(row.shape_id.into()).or_default().push((
            row.shape_pt_sequence,
            Point(row.shape_pt_lat, row.shape_pt_lon),
        ));
        Ok(())
    })?;
    Ok(points
        .into_iter()
        .map(|(id, mut points)| {
            points.sort_by_key(|(sequence, _)| *sequence);
            (id, points.into_iter().map(|(_, point)| point).collect())
        })
        .collect())
}

fn for_each<R: Read + Seek, T: DeserializeOwned>(
    zip: &mut ZipArchive<R>,
    file: &'static str,
    mut handle: impl FnMut(T) -> Result<(), GtfsError>,
) -> Result<(), GtfsError> {
    for row in open(zip, file)?.deserialize() {
        handle(row.map_err(|source| GtfsError::Csv { file, source })?)?;
    }
    Ok(())
}

/// Like `for_each`, but only converts rows whose `column` is in `wanted`.
fn for_each_matching<R: Read + Seek, T: DeserializeOwned>(
    zip: &mut ZipArchive<R>,
    file: &'static str,
    column: &'static str,
    wanted: &HashSet<&str>,
    mut handle: impl FnMut(T) -> Result<(), GtfsError>,
) -> Result<(), GtfsError> {
    let csv_error = |source| GtfsError::Csv { file, source };
    let mut reader = open(zip, file)?;
    let headers = reader.headers().map_err(csv_error)?.clone();
    let position = headers
        .iter()
        .position(|name| name == column)
        .ok_or(GtfsError::MissingColumn { file, column })?;
    for record in reader.records() {
        let record = record.map_err(csv_error)?;
        if record.get(position).is_some_and(|id| wanted.contains(id)) {
            handle(record.deserialize(Some(&headers)).map_err(csv_error)?)?;
        }
    }
    Ok(())
}

fn open<'a, R: Read + Seek>(
    zip: &'a mut ZipArchive<R>,
    file: &str,
) -> Result<Reader<impl Read + 'a>, GtfsError> {
    // MiWay pads some values with spaces.
    Ok(ReaderBuilder::new()
        .trim(Trim::All)
        .from_reader(zip.by_name(file)?))
}

fn has_file<R: Read + Seek>(zip: &ZipArchive<R>, file: &str) -> bool {
    zip.index_for_name(file).is_some()
}

pub(super) fn parse_date(text: &str) -> Result<NaiveDate, GtfsError> {
    let invalid = || GtfsError::InvalidDate(text.to_owned());
    if text.len() != 8 || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(invalid());
    }
    NaiveDate::parse_from_str(text, "%Y%m%d").map_err(|_| invalid())
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{domain::schedule::Schedule, gtfs::test_feed::TestFeed};

    fn extract_feed(feed: &TestFeed) -> Result<ScheduleData, GtfsError> {
        extract(std::io::Cursor::new(feed.zip()), Some("tag".to_owned()))
    }

    fn dates(data: &ScheduleData, service: &str) -> Vec<String> {
        data.calendar.services[&service.into()]
            .iter()
            .map(ToString::to_string)
            .collect()
    }

    #[test]
    fn keeps_only_route_90() {
        let data = extract_feed(&TestFeed::new()).unwrap();
        assert_eq!(data.etag.as_deref(), Some("tag"));
        assert_eq!(data.route.long_name, "Terragar-Copenhagen Loop");
        let ids: Vec<_> = data.trips.iter().map(|trip| trip.id.as_str()).collect();
        assert_eq!(ids, ["c1", "t1"]);
        let stops: Vec<_> = data.stops.iter().map(|stop| stop.id.as_str()).collect();
        assert_eq!(stops, ["2244", "2274", "4531", "6002"]);
        assert_eq!(data.shapes.len(), 1);
        Schedule::new(data).unwrap();
    }

    #[test]
    fn sorts_rows_and_trims_padding() {
        let data = extract_feed(&TestFeed::new()).unwrap();
        let sequences: Vec<_> = data.trips[1]
            .stop_times
            .iter()
            .map(|s| s.sequence)
            .collect();
        assert_eq!(sequences, [1, 2, 10]);
        assert_eq!(
            data.shapes[&"s1".into()],
            [Point(43.1, -79.1), Point(43.2, -79.2)]
        );
        assert_eq!(data.stops[0].position, Point(43.583618, -79.759036));
    }

    #[test]
    fn reads_boarding_rules_and_optional_ids() {
        let data = extract_feed(&TestFeed::new()).unwrap();
        let (copenhagen, terragar) = (&data.trips[0], &data.trips[1]);
        let boarding: Vec<_> = terragar.stop_times.iter().map(|s| s.can_board).collect();
        assert_eq!(boarding, [true, true, false]);
        assert_eq!(terragar.block_id, Some("b1".into()));
        assert_eq!(terragar.shape_id, Some("s1".into()));
        assert_eq!(copenhagen.block_id, None);
        // The feed names a shape that it does not contain.
        assert_eq!(copenhagen.shape_id, None);
    }

    #[test]
    fn reads_dates_from_calendar_dates_alone() {
        let data = extract_feed(&TestFeed::new()).unwrap();
        assert_eq!(dates(&data, "wk"), ["2026-12-24", "2026-12-28"]);
        // The range covers every route, including Saturday service on another.
        assert_eq!(data.calendar.valid_to.to_string(), "2027-01-02");
    }

    #[test]
    fn combines_a_weekly_pattern_with_exceptions() {
        let feed = TestFeed::new()
            .with(
                "calendar.txt",
                "service_id,monday,tuesday,wednesday,thursday,friday,saturday,sunday,start_date,end_date\n\
                 wk,1,1,1,1,1,0,0,20261223,20261229\n",
            )
            .with(
                "calendar_dates.txt",
                "service_id,date,exception_type\nwk,20261225,2\nwk,20261226,1\n",
            );
        assert_eq!(
            dates(&extract_feed(&feed).unwrap(), "wk"),
            [
                "2026-12-23",
                "2026-12-24",
                "2026-12-26",
                "2026-12-28",
                "2026-12-29"
            ]
        );
    }

    #[test]
    fn a_trip_whose_dates_were_all_removed_is_dropped() {
        let feed = TestFeed::new().with(
            "calendar_dates.txt",
            "service_id,date,exception_type\nwk,20261224,2\nsat,20261226,1\n",
        );
        assert!(extract_feed(&feed).unwrap().trips.is_empty());
    }

    #[test]
    fn reports_unusable_files() {
        let error = |feed: TestFeed| extract_feed(&feed).unwrap_err();
        let new = TestFeed::new;

        assert!(matches!(
            extract(std::io::Cursor::new(b"not a zip".to_vec()), None),
            Err(GtfsError::Zip(_))
        ));
        assert!(matches!(
            error(new().without("trips.txt")),
            GtfsError::Zip(_)
        ));
        assert!(matches!(
            error(new().without("calendar_dates.txt")),
            GtfsError::NoCalendar
        ));
        assert!(matches!(
            error(new().with("routes.txt", "route_id,route_short_name\n1,1\n")),
            GtfsError::RouteCount(0)
        ));
        assert!(matches!(
            error(new().with("stop_times.txt", "wrong\nx\n")),
            GtfsError::MissingColumn {
                column: "trip_id",
                ..
            }
        ));
        assert!(matches!(
            error(new().with(
                "calendar_dates.txt",
                "service_id,date,exception_type\nwk,2026-1-1,1\n"
            )),
            GtfsError::InvalidDate(_)
        ));
        assert!(matches!(
            error(new().with(
                "stop_times.txt",
                "trip_id,arrival_time,departure_time,stop_id,stop_sequence,pickup_type\n\
                 t1,,07:00:00,2244,1,0\n"
            )),
            GtfsError::InvalidTime { .. }
        ));
    }
}
