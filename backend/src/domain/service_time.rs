//! GTFS times of day, which are not ordinary clock times.

use std::{fmt, str::FromStr};

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, TimeZone, Utc};
use chrono_tz::{America::Toronto, Tz};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Seconds since the start of a service day. This can pass 24:00: a bus at
/// 00:30 may belong to the previous day's service as 24:30.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ServiceTime(u32);

#[derive(Debug, Error, PartialEq, Eq)]
#[error("{0:?} is not a time such as 07:05:00")]
pub struct InvalidServiceTime(String);

impl ServiceTime {
    /// The real moment at which this time occurs on a service date.
    ///
    /// GTFS counts from noon minus 12 hours, not from midnight. They differ on
    /// the two days a year when the clocks change.
    pub fn on(self, date: NaiveDate) -> DateTime<Tz> {
        noon(date) - Duration::hours(12) + Duration::seconds(i64::from(self.0))
    }

    /// Negative if this is the earlier of the two.
    pub fn since(self, earlier: Self) -> Duration {
        Duration::seconds(i64::from(self.0) - i64::from(earlier.0))
    }
}

fn noon(date: NaiveDate) -> DateTime<Tz> {
    let noon = date.and_time(NaiveTime::MIN) + Duration::hours(12);
    // `earliest` is `None` only for a time skipped by a clock change. Toronto
    // changes at night, so the UTC-5 fallback exists only to avoid a panic.
    Toronto
        .from_local_datetime(&noon)
        .earliest()
        .unwrap_or_else(|| Toronto.from_utc_datetime(&(noon + Duration::hours(5))))
}

/// Today's date in Toronto, wherever the server is.
pub fn toronto_date(now: DateTime<Utc>) -> NaiveDate {
    now.with_timezone(&Toronto).date_naive()
}

impl FromStr for ServiceTime {
    type Err = InvalidServiceTime;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let parse = || {
            let mut parts = text.trim().split(':').map(|part| {
                let valid =
                    matches!(part.len(), 1 | 2) && part.bytes().all(|byte| byte.is_ascii_digit());
                if valid {
                    part.parse::<u32>().ok()
                } else {
                    None
                }
            });
            // Inside a closure returning `Option`, `?` means "stop with None".
            let (hours, minutes, seconds) = (parts.next()??, parts.next()??, parts.next()??);
            (parts.next().is_none() && minutes < 60 && seconds < 60)
                .then_some(Self(hours * 3600 + minutes * 60 + seconds))
        };
        parse().ok_or_else(|| InvalidServiceTime(text.to_owned()))
    }
}

impl fmt::Display for ServiceTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (hours, minutes, seconds) = (self.0 / 3600, self.0 / 60 % 60, self.0 % 60);
        write!(f, "{hours:02}:{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(time: &str, date: &str) -> String {
        time.parse::<ServiceTime>()
            .unwrap()
            .on(date.parse().unwrap())
            .to_rfc3339()
    }

    #[test]
    fn reads_and_prints_times() {
        for (text, printed) in [("7:05:09", "07:05:09"), ("24:30:00", "24:30:00")] {
            assert_eq!(text.parse::<ServiceTime>().unwrap().to_string(), printed);
        }
    }

    #[test]
    fn rejects_malformed_times() {
        for text in [
            "",
            "7:05",
            "07:60:00",
            "07:05:60",
            "-7:05:00",
            "+7:05:00",
            "07:05:00:00",
            "ab:00:00",
            "100:00:00",
        ] {
            assert!(text.parse::<ServiceTime>().is_err(), "{text}");
        }
    }

    #[test]
    fn times_after_24_00_fall_on_the_next_day() {
        assert_eq!(at("23:35:00", "2026-12-24"), "2026-12-24T23:35:00-05:00");
        assert_eq!(at("24:30:00", "2026-12-24"), "2026-12-25T00:30:00-05:00");
    }

    #[test]
    fn follows_the_clock_when_it_changes() {
        // Clocks go forward on 2027-03-14 and back on 2026-11-01.
        assert_eq!(at("08:00:00", "2027-03-14"), "2027-03-14T08:00:00-04:00");
        assert_eq!(at("08:00:00", "2026-11-01"), "2026-11-01T08:00:00-05:00");
        // Trips from the evening before run through the change itself.
        assert_eq!(at("27:00:00", "2027-03-13"), "2027-03-14T04:00:00-04:00");
        assert_eq!(at("27:00:00", "2026-10-31"), "2026-11-01T02:00:00-05:00");
    }

    #[test]
    fn today_is_the_date_in_toronto() {
        let now = "2026-12-25T03:00:00Z".parse().unwrap();
        assert_eq!(toronto_date(now), "2026-12-24".parse().unwrap());
    }
}
