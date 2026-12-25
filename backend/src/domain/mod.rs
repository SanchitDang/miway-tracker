//! Route 90 rules in plain Rust. Nothing here knows about HTTP or reads the
//! system clock: the current time is always passed in.

pub mod calendar;
pub mod geometry;
pub mod ids;
pub mod live;
pub mod schedule;
pub mod service_time;
