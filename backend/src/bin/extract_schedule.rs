//! Rebuilds `data/route90.json` from MiWay's current schedule.
//!
//! Run it from the `backend` folder: `cargo run --release --bin extract_schedule`

use std::{error::Error, fs, io::Cursor};

use whereismybus_backend::{
    domain::schedule::Schedule,
    gtfs::static_feed,
    services::static_feed_client::{Download, MIWAY_STATIC_URL, StaticFeedClient},
};

const OUTPUT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/data/route90.json");

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let client = StaticFeedClient::new(MIWAY_STATIC_URL)?;
    let Download::New { bytes, etag } = client.download(None).await? else {
        return Err("MiWay sent no schedule".into());
    };
    let schedule = Schedule::new(static_feed::extract(Cursor::new(bytes), etag)?)?;
    let data = schedule.data();

    fs::write(OUTPUT, serde_json::to_string(data)? + "\n")?;
    println!(
        "Wrote {} trips, {} stops and {} shapes, valid {} to {}",
        data.trips.len(),
        data.stops.len(),
        data.shapes.len(),
        data.calendar.valid_from,
        data.calendar.valid_to
    );
    Ok(())
}
