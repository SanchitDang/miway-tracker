//! Decodes MiWay's live feeds, which use Protocol Buffers.
//!
//! A Protocol Buffers message is a list of numbered fields without names. Each
//! `tag` below is a number from the GTFS-Realtime specification, and Prost
//! writes the decoding code from it. Only the fields we use are listed; Prost
//! skips the rest.
//!
//! Prost turns an absent optional field into `None`, not zero. That is how a
//! missing speed stays different from a speed of 0.

use chrono::{DateTime, Utc};
use prost::Message;
use thiserror::Error;

use super::static_feed::parse_date;
use crate::domain::{
    live::{StopPrediction, TripPrediction, TripRef, VehicleReport},
    schedule::Point,
};

#[derive(Clone, PartialEq, Message)]
pub struct FeedMessage {
    #[prost(message, optional, tag = "1")]
    pub header: Option<FeedHeader>,
    #[prost(message, repeated, tag = "2")]
    pub entity: Vec<FeedEntity>,
}

#[derive(Clone, PartialEq, Message)]
pub struct FeedHeader {
    #[prost(uint64, optional, tag = "3")]
    pub timestamp: Option<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct FeedEntity {
    #[prost(string, tag = "1")]
    pub id: String,
    #[prost(message, optional, tag = "3")]
    pub trip_update: Option<TripUpdate>,
    #[prost(message, optional, tag = "4")]
    pub vehicle: Option<VehiclePosition>,
}

#[derive(Clone, PartialEq, Message)]
pub struct VehiclePosition {
    #[prost(message, optional, tag = "1")]
    pub trip: Option<TripDescriptor>,
    #[prost(message, optional, tag = "2")]
    pub position: Option<Position>,
    #[prost(uint64, optional, tag = "5")]
    pub timestamp: Option<u64>,
    #[prost(message, optional, tag = "8")]
    pub vehicle: Option<VehicleDescriptor>,
}

#[derive(Clone, PartialEq, Message)]
pub struct TripDescriptor {
    #[prost(string, optional, tag = "1")]
    pub trip_id: Option<String>,
    #[prost(string, optional, tag = "3")]
    pub start_date: Option<String>,
    #[prost(int32, optional, tag = "4")]
    pub schedule_relationship: Option<i32>,
    #[prost(string, optional, tag = "5")]
    pub route_id: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Position {
    #[prost(float, tag = "1")]
    pub latitude: f32,
    #[prost(float, tag = "2")]
    pub longitude: f32,
    #[prost(float, optional, tag = "3")]
    pub bearing: Option<f32>,
    #[prost(float, optional, tag = "5")]
    pub speed: Option<f32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct VehicleDescriptor {
    #[prost(string, optional, tag = "1")]
    pub id: Option<String>,
    #[prost(string, optional, tag = "2")]
    pub label: Option<String>,
}

#[derive(Clone, PartialEq, Message)]
pub struct TripUpdate {
    #[prost(message, optional, tag = "1")]
    pub trip: Option<TripDescriptor>,
    #[prost(message, repeated, tag = "2")]
    pub stop_time_update: Vec<StopTimeUpdate>,
    #[prost(uint64, optional, tag = "4")]
    pub timestamp: Option<u64>,
}

#[derive(Clone, PartialEq, Message)]
pub struct StopTimeUpdate {
    #[prost(uint32, optional, tag = "1")]
    pub stop_sequence: Option<u32>,
    #[prost(message, optional, tag = "2")]
    pub arrival: Option<StopTimeEvent>,
    #[prost(message, optional, tag = "3")]
    pub departure: Option<StopTimeEvent>,
    #[prost(string, optional, tag = "4")]
    pub stop_id: Option<String>,
    #[prost(int32, optional, tag = "5")]
    pub schedule_relationship: Option<i32>,
}

#[derive(Clone, PartialEq, Message)]
pub struct StopTimeEvent {
    #[prost(int64, optional, tag = "2")]
    pub time: Option<i64>,
}

const TRIP_CANCELED: i32 = 3;
const STOP_SKIPPED: i32 = 1;

#[derive(Debug, Error)]
pub enum RealtimeError {
    #[error("the live feed cannot be decoded: {0}")]
    Decode(#[from] prost::DecodeError),
    /// An empty file decodes without error, so this check matters.
    #[error("the live feed has no valid publishing time")]
    NoTimestamp,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decoded<T> {
    pub published_at: DateTime<Utc>,
    pub items: Vec<T>,
}

/// `wanted` decides from the feed's route and trip IDs whether to keep an
/// entry. Unusable entries are skipped, so one bad bus can't hide the others.
pub fn decode_vehicles(
    bytes: &[u8],
    wanted: impl Fn(Option<&str>, Option<&str>) -> bool,
) -> Result<Decoded<VehicleReport>, RealtimeError> {
    let (published_at, entities) = decode(bytes)?;
    let items = entities
        .into_iter()
        .filter_map(|entity| {
            let vehicle = entity.vehicle?;
            if !is_wanted(vehicle.trip.as_ref(), &wanted) {
                return None;
            }
            let position = vehicle.position?;
            let descriptor = vehicle.vehicle.unwrap_or_default();
            Some(VehicleReport {
                id: non_empty(descriptor.id).unwrap_or(entity.id),
                label: non_empty(descriptor.label),
                trip: vehicle.trip.and_then(trip_ref),
                position: valid_point(position.latitude, position.longitude)?,
                bearing: position.bearing.filter(|b| (0.0..=360.0).contains(b)),
                // 50 m/s is 180 km/h, which no city bus reaches.
                speed: position.speed.filter(|s| (0.0..=50.0).contains(s)),
                reported_at: vehicle.timestamp.and_then(unix_time),
            })
        })
        .collect();
    Ok(Decoded {
        published_at,
        items,
    })
}

pub fn decode_predictions(
    bytes: &[u8],
    wanted: impl Fn(Option<&str>, Option<&str>) -> bool,
) -> Result<Decoded<TripPrediction>, RealtimeError> {
    let (published_at, entities) = decode(bytes)?;
    let items = entities
        .into_iter()
        .filter_map(|entity| {
            let update = entity.trip_update?;
            if !is_wanted(update.trip.as_ref(), &wanted) {
                return None;
            }
            let descriptor = update.trip?;
            let canceled = descriptor.schedule_relationship == Some(TRIP_CANCELED);
            Some(TripPrediction {
                trip: trip_ref(descriptor)?,
                canceled,
                updated_at: update.timestamp.and_then(unix_time),
                stops: update
                    .stop_time_update
                    .into_iter()
                    .map(|stop| StopPrediction {
                        sequence: stop.stop_sequence,
                        stop_id: non_empty(stop.stop_id).map(Into::into),
                        arrival: event_time(stop.arrival),
                        departure: event_time(stop.departure),
                        skipped: stop.schedule_relationship == Some(STOP_SKIPPED),
                    })
                    .collect(),
            })
        })
        .collect();
    Ok(Decoded {
        published_at,
        items,
    })
}

fn decode(bytes: &[u8]) -> Result<(DateTime<Utc>, Vec<FeedEntity>), RealtimeError> {
    let message = FeedMessage::decode(bytes)?;
    let published_at = message
        .header
        .and_then(|header| header.timestamp)
        .and_then(unix_time)
        .ok_or(RealtimeError::NoTimestamp)?;
    Ok((published_at, message.entity))
}

fn is_wanted(
    trip: Option<&TripDescriptor>,
    wanted: impl Fn(Option<&str>, Option<&str>) -> bool,
) -> bool {
    trip.is_some_and(|trip| wanted(trip.route_id.as_deref(), trip.trip_id.as_deref()))
}

fn trip_ref(trip: TripDescriptor) -> Option<TripRef> {
    Some(TripRef {
        trip_id: non_empty(trip.trip_id)?.into(),
        service_date: trip.start_date.and_then(|date| parse_date(&date).ok()),
    })
}

fn event_time(event: Option<StopTimeEvent>) -> Option<DateTime<Utc>> {
    unix_time(u64::try_from(event?.time?).ok()?)
}

/// Zero means "not set", rather than 1970.
fn unix_time(seconds: u64) -> Option<DateTime<Utc>> {
    DateTime::from_timestamp(i64::try_from(seconds).ok().filter(|s| *s > 0)?, 0)
}

/// Rejects impossible places, and 0,0, which devices send without a GPS fix.
fn valid_point(latitude: f32, longitude: f32) -> Option<Point> {
    let valid = (-90.0..=90.0).contains(&latitude)
        && (-180.0..=180.0).contains(&longitude)
        && (latitude, longitude) != (0.0, 0.0);
    valid.then(|| Point(latitude.into(), longitude.into()))
}

fn non_empty(value: Option<String>) -> Option<String> {
    value.filter(|text| !text.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_798_166_402;

    fn descriptor(route: &str, trip: &str) -> TripDescriptor {
        TripDescriptor {
            trip_id: Some(trip.to_owned()),
            start_date: Some("20261224".to_owned()),
            route_id: Some(route.to_owned()),
            schedule_relationship: None,
        }
    }

    fn bus(trip: TripDescriptor) -> VehiclePosition {
        VehiclePosition {
            trip: Some(trip),
            position: Some(Position {
                latitude: 43.5,
                longitude: -79.75,
                bearing: Some(180.0),
                speed: None,
            }),
            timestamp: Some(NOW),
            vehicle: Some(VehicleDescriptor {
                id: Some("4458".to_owned()),
                label: Some("2458".to_owned()),
            }),
        }
    }

    fn feed(entity: Vec<FeedEntity>) -> Vec<u8> {
        FeedMessage {
            header: Some(FeedHeader {
                timestamp: Some(NOW),
            }),
            entity,
        }
        .encode_to_vec()
    }

    fn vehicles(vehicles: Vec<VehiclePosition>) -> Vec<VehicleReport> {
        let entities = vehicles
            .into_iter()
            .map(|vehicle| FeedEntity {
                id: "entity".to_owned(),
                vehicle: Some(vehicle),
                trip_update: None,
            })
            .collect();
        decode_vehicles(&feed(entities), |route, trip| {
            route == Some("90") || trip == Some("known")
        })
        .unwrap()
        .items
    }

    #[test]
    fn keeps_route_90_by_route_or_by_trip() {
        let mut no_route = descriptor("", "known");
        no_route.route_id = None;
        let found = vehicles(vec![
            bus(descriptor("90", "new-trip")),
            bus(no_route),
            bus(descriptor("10", "other")),
            VehiclePosition {
                trip: None,
                ..bus(descriptor("90", "x"))
            },
        ]);
        let trips: Vec<_> = found
            .iter()
            .map(|v| v.trip.as_ref().unwrap().trip_id.as_str())
            .collect();
        assert_eq!(trips, ["new-trip", "known"]);
    }

    #[test]
    fn a_missing_speed_is_not_zero() {
        let mut stopped = bus(descriptor("90", "t"));
        stopped.position.as_mut().unwrap().speed = Some(0.0);
        let found = vehicles(vec![bus(descriptor("90", "t")), stopped]);
        assert_eq!(found[0].speed, None);
        assert_eq!(found[1].speed, Some(0.0));
    }

    #[test]
    fn tolerates_missing_and_nonsense_values() {
        let mut bare = bus(descriptor("90", ""));
        bare.vehicle = None;
        bare.timestamp = None;
        bare.position.as_mut().unwrap().speed = Some(f32::NAN);
        let mut no_fix = bus(descriptor("90", "t"));
        no_fix.position = Some(Position::default());
        let mut no_position = bus(descriptor("90", "t"));
        no_position.position = None;

        let found = vehicles(vec![bare, no_fix, no_position]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "entity");
        assert_eq!(found[0].trip, None);
        assert_eq!(found[0].speed, None);
        assert_eq!(found[0].reported_at, None);
    }

    #[test]
    fn reads_predictions_cancellations_and_skipped_stops() {
        let update = |relationship| FeedEntity {
            id: "e".to_owned(),
            vehicle: None,
            trip_update: Some(TripUpdate {
                trip: Some(TripDescriptor {
                    schedule_relationship: relationship,
                    ..descriptor("90", "t")
                }),
                timestamp: Some(NOW),
                stop_time_update: vec![StopTimeUpdate {
                    stop_sequence: Some(4),
                    stop_id: Some("2208".to_owned()),
                    arrival: None,
                    departure: Some(StopTimeEvent {
                        time: Some(NOW as i64),
                    }),
                    schedule_relationship: Some(STOP_SKIPPED),
                }],
            }),
        };
        let bytes = feed(vec![update(None), update(Some(TRIP_CANCELED))]);
        let found = decode_predictions(&bytes, |_, _| true).unwrap().items;
        assert_eq!([found[0].canceled, found[1].canceled], [false, true]);
        let stop = &found[0].stops[0];
        assert!(stop.skipped);
        assert_eq!(stop.arrival, None);
        assert_eq!(stop.departure.unwrap().timestamp(), NOW as i64);
    }

    #[test]
    fn rejects_empty_and_malformed_feeds() {
        let decode = |bytes: &[u8]| decode_vehicles(bytes, |_, _| true);
        assert!(matches!(decode(b""), Err(RealtimeError::NoTimestamp)));
        assert!(matches!(
            decode(b"<html>Sorry</html>"),
            Err(RealtimeError::Decode(_))
        ));
        let whole = feed(vec![FeedEntity {
            id: "e".to_owned(),
            vehicle: Some(bus(descriptor("90", "t"))),
            trip_update: None,
        }]);
        assert!(decode(&whole[..whole.len() - 3]).is_err());
    }
}
