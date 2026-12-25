//! Distances on the map and along a route line.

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

/// One place where a route line comes close to a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pass {
    /// Metres from the start of the line.
    pub along: f64,
    /// Metres between the point and the line.
    pub offset: f64,
}

/// A route line that can be measured along.
///
/// Route 90 doubles back beside itself, so one point can match several places
/// on its line. Nothing here picks the nearest and hopes: callers must use the
/// order of stops, or where the bus was before.
#[derive(Debug)]
pub struct RoutePath {
    origin: Point,
    segments: Vec<Segment>,
}

#[derive(Debug)]
struct Segment {
    start: (f64, f64),
    vector: (f64, f64),
    length: f64,
    /// Metres from the start of the line to the start of this segment.
    along: f64,
}

impl RoutePath {
    /// `None` if the line has no length.
    pub fn new(points: &[Point]) -> Option<Self> {
        let origin = *points.first()?;
        let mut along = 0.0;
        let mut segments = Vec::with_capacity(points.len());
        for pair in points.windows(2) {
            let (start, end) = (flat(origin, pair[0]), flat(origin, pair[1]));
            let vector = (end.0 - start.0, end.1 - start.1);
            let length = vector.0.hypot(vector.1);
            if length > 0.0 {
                segments.push(Segment {
                    start,
                    vector,
                    length,
                    along,
                });
                along += length;
            }
        }
        (!segments.is_empty()).then_some(Self { origin, segments })
    }

    /// Every place where the line comes within `reach` metres of a point.
    pub fn passes(&self, point: Point, reach: f64) -> Vec<Pass> {
        let (x, y) = flat(self.origin, point);
        self.segments
            .iter()
            .filter_map(|segment| {
                let (dx, dy) = (x - segment.start.0, y - segment.start.1);
                let (vx, vy) = segment.vector;
                // How far along the segment its closest point lies, from 0 to 1.
                let share = ((dx * vx + dy * vy) / segment.length.powi(2)).clamp(0.0, 1.0);
                let offset = (dx - share * vx).hypot(dy - share * vy);
                (offset <= reach).then_some(Pass {
                    along: segment.along + share * segment.length,
                    offset,
                })
            })
            .collect()
    }

    /// Places points along the line in the order given, keeping the total
    /// distance from the line as small as possible. `None` if they don't fit.
    ///
    /// Taking the best place for each point in turn can block a later one, so
    /// this keeps the best way to reach every candidate and decides at the end.
    pub fn place_in_order(&self, points: &[Point], reach: f64) -> Option<Vec<f64>> {
        struct Step {
            along: f64,
            cost: f64,
            /// Position of the step before, in the previous layer.
            from: usize,
        }

        let mut layers: Vec<Vec<Step>> = Vec::with_capacity(points.len());
        for point in points {
            let passes = self.passes(*point, reach).into_iter();
            let layer: Vec<Step> = match layers.last() {
                None => passes
                    .map(|pass| Step {
                        along: pass.along,
                        cost: pass.offset.powi(2),
                        from: 0,
                    })
                    .collect(),
                Some(previous) => passes
                    .filter_map(|pass| {
                        let (from, best) = previous
                            .iter()
                            .enumerate()
                            .filter(|(_, step)| step.along <= pass.along)
                            .min_by(|a, b| a.1.cost.total_cmp(&b.1.cost))?;
                        Some(Step {
                            along: pass.along,
                            cost: best.cost + pass.offset.powi(2),
                            from,
                        })
                    })
                    .collect(),
            };
            layers.push(layer);
        }

        // Follow the cheapest ending back to the start.
        let mut index = layers
            .last()?
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.cost.total_cmp(&b.1.cost))?
            .0;
        let mut placed = Vec::with_capacity(layers.len());
        for layer in layers.iter().rev() {
            let step = layer.get(index)?;
            placed.push(step.along);
            index = step.from;
        }
        placed.reverse();
        Some(placed)
    }
}

/// Metres east and north of an origin. Treating the ground as flat is accurate
/// enough over the few kilometres of one route.
fn flat(origin: Point, point: Point) -> (f64, f64) {
    const METERS_PER_DEGREE: f64 = 111_195.0;
    (
        (point.1 - origin.1) * METERS_PER_DEGREE * origin.0.to_radians().cos(),
        (point.0 - origin.0) * METERS_PER_DEGREE,
    )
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

    /// Out along a street for about 1,112 m and back the same way.
    fn there_and_back() -> RoutePath {
        RoutePath::new(&[
            Point(43.50, -79.75),
            Point(43.51, -79.75),
            Point(43.50, -79.75),
        ])
        .unwrap()
    }

    #[test]
    fn finds_every_pass_of_a_line_that_doubles_back() {
        let passes = there_and_back().passes(Point(43.503, -79.75), 20.0);
        let along: Vec<_> = passes.iter().map(|p| p.along.round()).collect();
        assert_eq!(along, [334.0, 1890.0]);
        assert!(
            there_and_back()
                .passes(Point(43.503, -79.74), 20.0)
                .is_empty()
        );
    }

    #[test]
    fn places_stops_by_their_order() {
        let place = |latitudes: &[f64]| {
            let points: Vec<_> = latitudes.iter().map(|&lat| Point(lat, -79.75)).collect();
            there_and_back()
                .place_in_order(&points, 20.0)
                .map(|placed| placed.iter().map(|m| m.round()).collect::<Vec<_>>())
        };
        // The same corner is served on the way out and on the way back.
        assert_eq!(
            place(&[43.503, 43.508, 43.503]),
            Some(vec![334.0, 890.0, 1890.0])
        );
        assert_eq!(place(&[43.503, 43.6]), None);
    }

    #[test]
    fn a_line_needs_a_length() {
        let point = Point(43.5, -79.75);
        assert!(RoutePath::new(&[]).is_none());
        assert!(RoutePath::new(&[point, point]).is_none());
    }
}
