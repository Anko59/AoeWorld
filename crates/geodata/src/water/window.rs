//! Which part of the source land reaches the projection. The azimuthal
//! equidistant projection turns a polygon that holds the map's antipode inside
//! out, so land is cut to boxes round the footprint in longitude/latitude
//! before it is projected. The cut is done here and not with a GDAL
//! intersection, which can fail on the invalid polygons of real sources.

use crate::GeodataError;
use aoe_map::MapRequest;
use gdal::vector::{Envelope, Geometry};
use serde_json::Value;
use std::fmt::Write;

/// Longest edge, in degrees, that is projected as one straight segment.
pub(super) const MAX_EDGE_DEGREES: f64 = 0.25;
/// Half height, in degrees, of the area cut out round the antipode.
const ANTIPODE_CUT_DEGREES: f64 = 5.0;

/// `[west, south, east, north]` in degrees.
pub(super) type Box4 = [f64; 4];
type Ring = Vec<[f64; 2]>;

/// Boxes around the footprint with a degree of margin; two where it wraps the
/// antimeridian, and pieces round the antipode where a box would hold it.
pub(super) fn geographic_window(request: MapRequest, side_meters: u64) -> Vec<Box4> {
    if request.is_whole_world() {
        return vec![[-180.0, -60.0, 180.0, 90.0]];
    }
    let latitude = f64::from(request.center_latitude_e7) / 10_000_000.0;
    let longitude = f64::from(request.center_longitude_e7) / 10_000_000.0;
    // Angular radius of the circle round the square footprint.
    let reach = side_meters as f64 * std::f64::consts::FRAC_1_SQRT_2 / 111_000.0 + 1.0;
    let south = (latitude - reach).max(-90.0);
    let north = (latitude + reach).min(90.0);
    let boxes = if south <= -90.0 || north >= 90.0 {
        vec![[-180.0, south, 180.0, north]]
    } else {
        // Exact longitude extent of a spherical cap that holds no pole.
        let half_width = (reach.to_radians().sin() / latitude.to_radians().cos())
            .min(1.0)
            .asin()
            .to_degrees();
        let (west, east) = (longitude - half_width, longitude + half_width);
        let mut boxes = vec![[west.max(-180.0), south, east.min(180.0), north]];
        if west < -180.0 {
            boxes.push([west + 360.0, south, 180.0, north]);
        }
        if east > 180.0 {
            boxes.push([-180.0, south, east - 360.0, north]);
        }
        boxes
    };
    let antipode = [(longitude + 360.0).rem_euclid(360.0) - 180.0, -latitude];
    cut_around(boxes, antipode)
}

/// Removes a small area round `point` from every box.
fn cut_around(boxes: Vec<Box4>, [longitude, latitude]: [f64; 2]) -> Vec<Box4> {
    let half_width = (ANTIPODE_CUT_DEGREES / latitude.to_radians().cos().abs()).min(90.0);
    let (south, north) = (
        latitude - ANTIPODE_CUT_DEGREES,
        latitude + ANTIPODE_CUT_DEGREES,
    );
    let mut pieces = boxes;
    // The shifted copies cover a cut that wraps the antimeridian.
    for shift in [-360.0, 0.0, 360.0] {
        let (west, east) = (
            longitude + shift - half_width,
            longitude + shift + half_width,
        );
        pieces = pieces
            .into_iter()
            .flat_map(|area| {
                let [w, s, e, n] = area;
                if east <= w || west >= e || north <= s || south >= n {
                    return vec![area];
                }
                let (inner_west, inner_east) = (w.max(west), e.min(east));
                [
                    [w, s, west, n],
                    [east, s, e, n],
                    [inner_west, s, inner_east, south],
                    [inner_west, north, inner_east, n],
                ]
                .into_iter()
                .filter(|[w, s, e, n]| w < e && s < n)
                .collect()
            })
            .collect();
    }
    pieces
}

pub(super) fn near_footprint(window: &[Box4], envelope: &Envelope) -> bool {
    window.iter().any(|[west, south, east, north]| {
        envelope.MinX <= *east
            && envelope.MaxX >= *west
            && envelope.MinY <= *north
            && envelope.MaxY >= *south
    })
}

/// The parts of a polygon (or multipolygon) inside the window, with no edge
/// longer than [`MAX_EDGE_DEGREES`].
pub(super) fn clipped_land(
    geometry: &Geometry,
    window: &[Box4],
) -> Result<Vec<Geometry>, GeodataError> {
    let polygons = polygons(&geometry.json()?)?;
    let mut parts = Vec::new();
    for rings in &polygons {
        for &area in window {
            let mut clipped = rings.iter().map(|ring| densify(&clip_ring(ring, area)));
            // Without an exterior ring the polygon has no land in this box.
            let Some(exterior) = clipped.next().filter(|ring| ring.len() >= 3) else {
                continue;
            };
            let holes = clipped.filter(|ring| ring.len() >= 3);
            let wkt = polygon_wkt(std::iter::once(exterior).chain(holes));
            parts.push(Geometry::from_wkt(&wkt)?);
        }
    }
    Ok(parts)
}

/// Unknown shapes fail: land must never be dropped without notice.
fn polygons(json: &str) -> Result<Vec<Vec<Ring>>, GeodataError> {
    let unreadable = || GeodataError::Preparation("coastline polygon cannot be read");
    let value: Value = serde_json::from_str(json).map_err(|_| unreadable())?;
    let coordinates = value["coordinates"].clone();
    match value["type"].as_str() {
        Some("Polygon") => {
            serde_json::from_value::<Vec<Vec<Vec<f64>>>>(coordinates).map(|polygon| vec![polygon])
        }
        Some("MultiPolygon") => serde_json::from_value::<Vec<Vec<Vec<Vec<f64>>>>>(coordinates),
        _ => return Err(unreadable()),
    }
    .map_err(|_| unreadable())?
    .into_iter()
    .map(|polygon| {
        polygon
            .into_iter()
            .map(|ring| {
                ring.into_iter()
                    .map(|point| match point[..] {
                        [x, y, ..] => Ok([x, y]),
                        _ => Err(unreadable()),
                    })
                    .collect()
            })
            .collect()
    })
    .collect()
}

/// Sutherland-Hodgman clipping of one ring to a box. It accepts any ring,
/// valid or not. The result is open: the last point joins the first.
pub(super) fn clip_ring(ring: &[[f64; 2]], [west, south, east, north]: Box4) -> Ring {
    let mut points = ring.to_vec();
    if points.len() > 1 && points.first() == points.last() {
        points.pop();
    }
    // (axis, bound, whether the kept side is above the bound)
    for (axis, bound, above) in [
        (0, west, true),
        (0, east, false),
        (1, south, true),
        (1, north, false),
    ] {
        let inside = |point: [f64; 2]| {
            if above {
                point[axis] >= bound
            } else {
                point[axis] <= bound
            }
        };
        let Some(&last) = points.last() else {
            break;
        };
        let mut previous = last;
        let mut kept = Vec::with_capacity(points.len() + 4);
        for &point in &points {
            if inside(point) != inside(previous) {
                let along = (bound - previous[axis]) / (point[axis] - previous[axis]);
                let other = 1 - axis;
                let mut crossing = [bound; 2];
                crossing[other] = previous[other] + along * (point[other] - previous[other]);
                kept.push(crossing);
            }
            if inside(point) {
                kept.push(point);
            }
            previous = point;
        }
        points = kept;
    }
    points
}

/// Splits long edges, so that a straight longitude/latitude edge keeps its
/// course in the projection.
pub(super) fn densify(ring: &[[f64; 2]]) -> Ring {
    let mut dense = Vec::with_capacity(ring.len());
    for (index, &[x, y]) in ring.iter().enumerate() {
        let [next_x, next_y] = ring[(index + 1) % ring.len()];
        let length = (next_x - x).abs().max((next_y - y).abs());
        let steps = (length / MAX_EDGE_DEGREES).ceil().max(1.0) as u32;
        for step in 0..steps {
            let along = f64::from(step) / f64::from(steps);
            dense.push([x + (next_x - x) * along, y + (next_y - y) * along]);
        }
    }
    dense
}

fn polygon_wkt(rings: impl Iterator<Item = Ring>) -> String {
    let mut wkt = String::from("POLYGON (");
    for (index, ring) in rings.enumerate() {
        wkt.push_str(if index == 0 { "(" } else { ",(" });
        for [x, y] in &ring {
            // Writing to a String cannot fail.
            let _ = write!(wkt, "{x} {y},");
        }
        let _ = write!(wkt, "{} {})", ring[0][0], ring[0][1]);
    }
    wkt.push(')');
    wkt
}
