use super::super::hydrology_sampling::{RiverReachGeometry, VectorFeature, line_position};
use super::super::{GeodataError, RiverTopologyCell, RiverTopologyGrid};
use super::Sampler;
use std::collections::BTreeMap;

const MAX_REACH_METADATA: usize = 100_000;
const MAX_REACH_CONNECTION_CENTIMETERS: i128 = 100_000;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct RiverReachMetadata {
    next_down_id: u32,
    distance_to_sink_centimeters: u32,
    start_x_centimeters: i32,
    start_y_centimeters: i32,
    end_x_centimeters: i32,
    end_y_centimeters: i32,
    length_centimeters: u32,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct RiverCellProjection {
    pub(super) reach_id: u32,
    pub(super) distance_from_start_centimeters: u32,
}

/// The bounded topology record of one reach, or `None` when it cannot safely
/// take part in the model (the corridor is still useful for evidence).
pub(super) fn reach_metadata(reach: &RiverReachGeometry) -> Option<(u32, RiverReachMetadata)> {
    let (Some(first), Some(last), Some(length)) = (
        reach.line_points.first().copied(),
        reach.line_points.last().copied(),
        polyline_length(&reach.line_points),
    ) else {
        return None;
    };
    let (Some(start_x), Some(start_y), Some(end_x), Some(end_y), Some(length_centimeters)) = (
        coordinate_to_centimeters(first.0),
        coordinate_to_centimeters(first.1),
        coordinate_to_centimeters(last.0),
        coordinate_to_centimeters(last.1),
        meters_to_centimeters(length),
    ) else {
        return None;
    };
    Some((
        reach.id,
        RiverReachMetadata {
            next_down_id: reach.next_down_id,
            distance_to_sink_centimeters: reach.distance_to_sink_centimeters,
            start_x_centimeters: start_x,
            start_y_centimeters: start_y,
            end_x_centimeters: end_x,
            end_y_centimeters: end_y,
            length_centimeters,
        },
    ))
}

impl Sampler {
    /// Applied in page order so the metadata cap keeps its sequential meaning.
    pub(super) fn record_reach(
        &mut self,
        id: u32,
        metadata: RiverReachMetadata,
    ) -> Result<(), GeodataError> {
        if let Some(existing) = self.river_reaches.get(&id) {
            if *existing != metadata {
                return Err(GeodataError::Preparation(
                    "HydroRIVERS topology disagrees for a repeated reach",
                ));
            }
            return Ok(());
        }
        if self.river_reaches.len() >= MAX_REACH_METADATA {
            // Preserve the evidence corridor but leave topology unsupported for
            // reaches beyond the bounded transient index.
            return Ok(());
        }
        self.river_reaches.insert(id, metadata);
        Ok(())
    }

    pub(super) fn resolve_river_topology(&self) -> Result<Option<RiverTopologyGrid>, GeodataError> {
        if self.river_reaches.is_empty() {
            return Ok(None);
        }
        let mut downstream_at_start = BTreeMap::new();
        for (&reach_id, reach) in &self.river_reaches {
            if reach.next_down_id == 0 {
                continue;
            }
            let Some(downstream) = self.river_reaches.get(&reach.next_down_id) else {
                continue;
            };
            let start_distance = endpoint_distance_squared(
                reach.start_x_centimeters,
                reach.start_y_centimeters,
                downstream,
            );
            let end_distance = endpoint_distance_squared(
                reach.end_x_centimeters,
                reach.end_y_centimeters,
                downstream,
            );
            let max_gap_squared =
                MAX_REACH_CONNECTION_CENTIMETERS * MAX_REACH_CONNECTION_CENTIMETERS;
            let at_start = if start_distance < end_distance && start_distance <= max_gap_squared {
                Some(true)
            } else if end_distance < start_distance && end_distance <= max_gap_squared {
                Some(false)
            } else {
                None
            };
            if let Some(at_start) = at_start {
                downstream_at_start.insert(reach_id, at_start);
            }
        }
        let mut cells = vec![None; self.river_cells.len()];
        for (index, projection) in self.river_cells.iter().enumerate() {
            let Some(projection) = projection else {
                continue;
            };
            let Some(reach) = self.river_reaches.get(&projection.reach_id) else {
                continue;
            };
            let Some(downstream_at_start) = downstream_at_start.get(&projection.reach_id) else {
                continue;
            };
            let station = projection
                .distance_from_start_centimeters
                .min(reach.length_centimeters);
            let distance_to_outlet = if *downstream_at_start {
                station
            } else {
                reach.length_centimeters - station
            };
            let distance_to_sink_centimeters =
                u64::from(reach.distance_to_sink_centimeters) + u64::from(distance_to_outlet);
            cells[index] = Some(RiverTopologyCell {
                reach_id: projection.reach_id,
                next_down_id: reach.next_down_id,
                distance_to_sink_centimeters,
            });
        }
        Ok(Some(RiverTopologyGrid { cells }))
    }
}

type NearestBest<'a> = Option<(&'a VectorFeature, f64, f64, u32)>;

fn consider<'a>(
    best: &mut NearestBest<'a>,
    feature: &'a VectorFeature,
    x: f64,
    y: f64,
    spacing: f64,
) {
    let Some(reach) = feature.river_reach.as_ref() else {
        return;
    };
    let Some((distance, station)) = line_position(&reach.line_points, x, y) else {
        return;
    };
    if reach.discharge < super::channels::base_discharge()
        || !super::channels::corridor_intersects_cell(
            &reach.line_points,
            x,
            y,
            spacing,
            corridor_half_width(reach.discharge),
        )
    {
        return;
    }
    let replace = best.as_ref().is_none_or(|(_, best_distance, _, best_id)| {
        distance.total_cmp(best_distance).is_lt()
            || (distance.total_cmp(best_distance).is_eq() && reach.id < *best_id)
    });
    if replace {
        *best = Some((feature, distance, station, reach.id));
    }
}

fn corridor_half_width(discharge: f64) -> f64 {
    (10.0 * discharge.sqrt()).clamp(5.0, 600.0) / 2.0
}

#[cfg(test)]
pub(super) fn nearest_river_reach(
    features: &[VectorFeature],
    x: f64,
    y: f64,
    spacing: f64,
) -> Option<(&VectorFeature, f64)> {
    let mut best = None;
    for feature in features {
        consider(&mut best, feature, x, y, spacing);
    }
    best.map(|(feature, _, station, _)| (feature, station))
}

/// Widest corridor half-width any reach can have (see `corridor_half_width`),
/// plus slack so a segment bucketed for it always covers its eligible cells.
const MAX_CORRIDOR_HALF_WIDTH: f64 = 301.0;

/// Uniform grid over one page's reaches, keyed by sample cell. A reach is
/// bucketed into every cell its segments touch when grown by
/// `MAX_CORRIDOR_HALF_WIDTH`, so querying a cell and its neighbours yields
/// a superset of the reaches `nearest_river_reach` could select there; the
/// shared eligibility test then decides exactly as the brute-force scan.
pub(super) struct RiverIndex<'a> {
    features: &'a [VectorFeature],
    buckets: Vec<Vec<u32>>,
    bounds: Vec<Option<(f64, f64, f64, f64)>>,
    seen: Vec<u32>,
    mark: u32,
    left: f64,
    top: f64,
    spacing: f64,
    width: usize,
    height: usize,
}

impl<'a> RiverIndex<'a> {
    pub(super) fn build(
        features: &'a [VectorFeature],
        left: f64,
        top: f64,
        spacing: f64,
        width: usize,
        height: usize,
    ) -> Self {
        let mut buckets = vec![Vec::new(); width * height];
        let mut bounds = vec![None; features.len()];
        for (index, feature) in features.iter().enumerate() {
            let Some(reach) = feature.river_reach.as_ref() else {
                continue;
            };
            let points = &reach.line_points;
            if points.len() < 2 {
                continue;
            }
            bounds[index] = Some(points.iter().fold(
                (
                    f64::INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::NEG_INFINITY,
                ),
                |(min_x, max_y, max_x, min_y), point| {
                    (
                        min_x.min(point.0),
                        max_y.max(point.1),
                        max_x.max(point.0),
                        min_y.min(point.1),
                    )
                },
            ));
            for pair in points.windows(2) {
                let min_x = pair[0].0.min(pair[1].0) - MAX_CORRIDOR_HALF_WIDTH;
                let max_x = pair[0].0.max(pair[1].0) + MAX_CORRIDOR_HALF_WIDTH;
                let min_y = pair[0].1.min(pair[1].1) - MAX_CORRIDOR_HALF_WIDTH;
                let max_y = pair[0].1.max(pair[1].1) + MAX_CORRIDOR_HALF_WIDTH;
                let gx0 = cell_of(min_x, left, spacing, width);
                let gx1 = cell_of(max_x, left, spacing, width);
                let gy0 = cell_of(top - max_y, 0.0, spacing, height);
                let gy1 = cell_of(top - min_y, 0.0, spacing, height);
                for gy in gy0..=gy1 {
                    for gx in gx0..=gx1 {
                        buckets[gy * width + gx].push(index as u32);
                    }
                }
            }
        }
        Self {
            seen: vec![0; features.len()],
            features,
            buckets,
            bounds,
            mark: 0,
            left,
            top,
            spacing,
            width,
            height,
        }
    }

    pub(super) fn nearest(
        &mut self,
        x: f64,
        y: f64,
        spacing: f64,
    ) -> Option<(&'a VectorFeature, f64)> {
        let gx = ((x - self.left) / self.spacing).floor() as i64;
        let gy = ((self.top - y) / self.spacing).floor() as i64;
        self.mark += 1;
        if self.mark == u32::MAX {
            self.seen.iter_mut().for_each(|seen| *seen = 0);
            self.mark = 1;
        }
        let mark = self.mark;
        let mut best = None;
        let half = spacing / 2.0;
        for near_y in gy - 1..=gy + 1 {
            for near_x in gx - 1..=gx + 1 {
                if near_x < 0
                    || near_y < 0
                    || near_x as usize >= self.width
                    || near_y as usize >= self.height
                {
                    continue;
                }
                let bucket = &self.buckets[near_y as usize * self.width + near_x as usize];
                for &index in bucket {
                    let index = index as usize;
                    if self.seen[index] == mark {
                        continue;
                    }
                    self.seen[index] = mark;
                    let feature = &self.features[index];
                    let Some(reach) = feature.river_reach.as_ref() else {
                        continue;
                    };
                    // A reach whose bounding box is farther from the cell
                    // than its corridor half-width cannot intersect it:
                    // every segment lies inside the box, so the box distance
                    // bounds the segment distance from above.
                    if let Some((min_x, max_y, max_x, min_y)) = self.bounds[index] {
                        let dx = (min_x - (x + half)).max((x - half) - max_x).max(0.0);
                        let dy = (min_y - (y + half)).max((y - half) - max_y).max(0.0);
                        if dx.hypot(dy) > corridor_half_width(reach.discharge) {
                            continue;
                        }
                    }
                    consider(&mut best, feature, x, y, spacing);
                }
            }
        }
        best.map(|(feature, _, station, _)| (feature, station))
    }
}

fn cell_of(value: f64, origin: f64, spacing: f64, cells: usize) -> usize {
    (((value - origin) / spacing).floor() as i64).clamp(0, cells as i64 - 1) as usize
}

pub(super) fn meters_to_centimeters(meters: f64) -> Option<u32> {
    let centimeters = meters * 100.0;
    (centimeters.is_finite() && (0.0..=f64::from(u32::MAX)).contains(&centimeters))
        .then(|| centimeters.round() as u32)
}

fn endpoint_distance_squared(x: i32, y: i32, reach: &RiverReachMetadata) -> i128 {
    let start_dx = i128::from(x) - i128::from(reach.start_x_centimeters);
    let start_dy = i128::from(y) - i128::from(reach.start_y_centimeters);
    let end_dx = i128::from(x) - i128::from(reach.end_x_centimeters);
    let end_dy = i128::from(y) - i128::from(reach.end_y_centimeters);
    (start_dx * start_dx + start_dy * start_dy).min(end_dx * end_dx + end_dy * end_dy)
}

fn polyline_length(points: &[(f64, f64)]) -> Option<f64> {
    (points.len() >= 2)
        .then(|| {
            points
                .windows(2)
                .map(|pair| {
                    let dx = pair[1].0 - pair[0].0;
                    let dy = pair[1].1 - pair[0].1;
                    (dx * dx + dy * dy).sqrt()
                })
                .sum::<f64>()
        })
        .filter(|length| length.is_finite())
}

fn coordinate_to_centimeters(meters: f64) -> Option<i32> {
    let centimeters = meters * 100.0;
    (centimeters.is_finite() && (i32::MIN as f64..=i32::MAX as f64).contains(&centimeters))
        .then(|| centimeters.round() as i32)
}

#[cfg(test)]
#[path = "../tests/topology.rs"]
mod tests;
