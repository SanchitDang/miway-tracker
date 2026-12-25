//! Distances on the map.

use super::schedule::Point;

/// Metres between two points in a straight line. This is not how far a bus has
/// to drive.
pub fn straight_line_meters(from: Point, to: Point) -> f64 {
    const EARTH_RADIUS: f64 = 6_371_000.0;
    let (lat1, lat2) = (from.0.to_radians(), to.0.to_radians());
    let (dlat, dlon) = (lat2 - lat1, (to.1 - from.1).to_radians());
    let a = (dlat / 2.0).sin().powi(2) + lat1.cos() * lat2.cos() * (dlon / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS * a.sqrt().min(1.0).asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn measures_known_distances() {
        let start = Point(43.5836, -79.7590);
        assert_eq!(straight_line_meters(start, start), 0.0);
        // One hundredth of a degree of latitude is about 1,112 m.
        let north = straight_line_meters(start, Point(43.5936, -79.7590));
        assert!((north - 1112.0).abs() < 1.0, "{north}");
        // Lines of longitude are closer together this far north.
        let east = straight_line_meters(start, Point(43.5836, -79.7490));
        assert!((east - 805.0).abs() < 2.0, "{east}");
    }
}
