//! Settings from environment variables, checked once at start-up.

use std::env::{self, VarError};

use axum::http::{HeaderValue, Uri};
use chrono::Duration;
use thiserror::Error;

use crate::domain::live::FreshnessLimits;

const DEFAULT_PORT: u16 = 8787;
const DEFAULT_LIVE_SECONDS: u32 = 90;
const DEFAULT_STALE_SECONDS: u32 = 300;
const DEFAULT_ALLOWED_ORIGINS: &str = "http://localhost:5173";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    pub port: u16,
    /// Websites whose browsers may call this API.
    pub allowed_origins: Vec<HeaderValue>,
    pub freshness: FreshnessLimits,
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("{0} is not valid text")]
    NotText(&'static str),
    #[error("PORT must be a number from 0 to 65535, got {0:?}")]
    InvalidPort(String),
    #[error("{0} must be a whole number of seconds, got {1:?}")]
    InvalidSeconds(&'static str, String),
    #[error("LIVE_MAX_AGE_SECONDS must be less than STALE_MAX_AGE_SECONDS")]
    FreshnessOrder,
    #[error("ALLOWED_ORIGINS must hold origins such as https://example.com, got {0:?}")]
    InvalidOrigin(String),
}

impl Config {
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| match env::var(name) {
            Ok(value) => Ok(Some(value)),
            Err(VarError::NotPresent) => Ok(None),
            Err(VarError::NotUnicode(_)) => Err(ConfigError::NotText(name)),
        })
    }

    /// Takes the lookup as a function so tests need not change the real
    /// environment, which every test shares.
    fn from_lookup(
        lookup: impl Fn(&'static str) -> Result<Option<String>, ConfigError>,
    ) -> Result<Self, ConfigError> {
        let port = match lookup("PORT")? {
            Some(value) => value
                .trim()
                .parse()
                .map_err(|_| ConfigError::InvalidPort(value))?,
            None => DEFAULT_PORT,
        };

        let origins =
            lookup("ALLOWED_ORIGINS")?.unwrap_or_else(|| DEFAULT_ALLOWED_ORIGINS.to_owned());
        // Collecting into a `Result` stops at the first invalid origin.
        let allowed_origins = origins
            .split(',')
            .map(str::trim)
            .filter(|origin| !origin.is_empty())
            .map(parse_origin)
            .collect::<Result<_, _>>()?;

        let seconds = |name, default| match lookup(name)? {
            Some(value) => value
                .trim()
                .parse::<u32>()
                .map_err(|_| ConfigError::InvalidSeconds(name, value)),
            None => Ok(default),
        };
        let live = seconds("LIVE_MAX_AGE_SECONDS", DEFAULT_LIVE_SECONDS)?;
        let stale = seconds("STALE_MAX_AGE_SECONDS", DEFAULT_STALE_SECONDS)?;
        if live >= stale {
            return Err(ConfigError::FreshnessOrder);
        }

        Ok(Self {
            port,
            allowed_origins,
            freshness: FreshnessLimits {
                live: Duration::seconds(live.into()),
                stale: Duration::seconds(stale.into()),
            },
        })
    }
}

/// Browsers compare origins exactly, so a stray path or trailing slash would
/// silently block the frontend. Reject it at start-up instead.
fn parse_origin(origin: &str) -> Result<HeaderValue, ConfigError> {
    let invalid = || ConfigError::InvalidOrigin(origin.to_owned());

    let uri: Uri = origin.parse().map_err(|_| invalid())?;
    let (Some(scheme @ ("http" | "https")), Some(authority)) = (uri.scheme_str(), uri.authority())
    else {
        return Err(invalid());
    };
    if format!("{scheme}://{authority}") != origin || authority.as_str().contains('@') {
        return Err(invalid());
    }
    HeaderValue::from_str(origin).map_err(|_| invalid())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(port: Option<&str>, origins: Option<&str>) -> Result<Config, ConfigError> {
        Config::from_lookup(|name| {
            Ok(match name {
                "PORT" => port,
                "ALLOWED_ORIGINS" => origins,
                _ => None,
            }
            .map(str::to_owned))
        })
    }

    #[test]
    fn uses_local_defaults() {
        let config = config(None, None).unwrap();
        assert_eq!(config.port, 8787);
        assert_eq!(config.allowed_origins, ["http://localhost:5173"]);
    }

    #[test]
    fn reads_the_port_and_several_origins() {
        let config = config(
            Some("10000"),
            Some("https://example.com, http://localhost:5173,"),
        )
        .unwrap();
        assert_eq!(config.port, 10000);
        assert_eq!(
            config.allowed_origins,
            ["https://example.com", "http://localhost:5173"]
        );
    }

    #[test]
    fn reads_and_checks_the_freshness_limits() {
        let read = |live: &str, stale: &str| {
            Config::from_lookup(|name| {
                Ok(match name {
                    "LIVE_MAX_AGE_SECONDS" => Some(live.to_owned()),
                    "STALE_MAX_AGE_SECONDS" => Some(stale.to_owned()),
                    _ => None,
                })
            })
            .map(|config| (config.freshness.live, config.freshness.stale))
        };
        assert_eq!(
            read("60", "120"),
            Ok((Duration::seconds(60), Duration::seconds(120)))
        );
        assert_eq!(read("120", "60"), Err(ConfigError::FreshnessOrder));
        assert_eq!(
            read("soon", "60"),
            Err(ConfigError::InvalidSeconds(
                "LIVE_MAX_AGE_SECONDS",
                "soon".to_owned()
            ))
        );
    }

    #[test]
    fn rejects_an_invalid_port() {
        for port in ["", "abc", "-1", "65536"] {
            assert_eq!(
                config(Some(port), None),
                Err(ConfigError::InvalidPort(port.to_owned()))
            );
        }
    }

    #[test]
    fn rejects_anything_that_is_not_an_exact_origin() {
        for origin in [
            "*",
            "example.com",
            "https://example.com/",
            "https://example.com/app",
            "ftp://example.com",
            "https://user@example.com",
        ] {
            assert_eq!(
                config(None, Some(origin)),
                Err(ConfigError::InvalidOrigin(origin.to_owned())),
                "{origin}"
            );
        }
    }
}
