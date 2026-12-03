use super::PAGE;
use aoe_map::MapRequest;
use std::f64::consts::{PI, TAU};

const EARTH_RADIUS_KM: f64 = 6_371.0088;
const LAND_KM2_PER_REACH: f64 = 100.0;

/// Approximate physical land area from the Natural Earth ocean coverage.
/// The world grid needs equal-latitude strip areas. Regional grids use the
/// spherical azimuthal-equidistant area correction at each sample centre.
pub(super) fn page_land_areas(
    request: MapRequest,
    side_meters: u64,
    axis: u16,
    ocean: &[u8],
) -> Vec<f64> {
    let axis = usize::from(axis);
    let axis_f64 = axis as f64;
    let page = usize::from(PAGE);
    let page_axis = axis.div_ceil(page);
    let spacing = side_meters as f64 / (1000.0 * axis_f64);
    let land_fraction = |coverage: u8| f64::from(100_u8.saturating_sub(coverage)) / 100.0;
    let mut land = vec![0.0; page_axis * page_axis];
    for (row, samples) in ocean.chunks_exact(axis).enumerate() {
        let page_row = row / page * page_axis;
        if request.is_whole_world() {
            let north = PI / 2.0 - PI * row as f64 / axis_f64;
            let south = north - PI / axis_f64;
            let area = EARTH_RADIUS_KM.powi(2) * (TAU / axis_f64) * (north.sin() - south.sin());
            for (column, &coverage) in samples.iter().enumerate() {
                land[page_row + column / page] += area * land_fraction(coverage);
            }
        } else {
            let north = (axis_f64 / 2.0 - row as f64 - 0.5) * spacing;
            for (column, &coverage) in samples.iter().enumerate() {
                let east = (column as f64 + 0.5 - axis_f64 / 2.0) * spacing;
                let angle = east.hypot(north) / EARTH_RADIUS_KM;
                let correction = if angle == 0.0 {
                    1.0
                } else {
                    angle.sin() / angle
                };
                land[page_row + column / page] +=
                    spacing * spacing * correction * land_fraction(coverage);
            }
        }
    }
    land
}

/// Distribute the whole map's reach allowance in stable page order. Carry
/// fractional allowances across pages so smaller pages do not each round up.
pub(super) fn page_reach_limits(land_areas: &[f64]) -> Vec<usize> {
    let total_land: f64 = land_areas.iter().sum();
    if total_land == 0.0 {
        return vec![0; land_areas.len()];
    }
    let reaches = (total_land / LAND_KM2_PER_REACH).round().max(1.0);
    let mut covered = 0.0;
    let mut assigned = 0;
    land_areas
        .iter()
        .map(|&land| {
            covered += land;
            let total = (covered * reaches / total_land).round() as usize;
            let limit = total - assigned;
            assigned = total;
            limit
        })
        .collect()
}

#[cfg(test)]
#[path = "../tests/sampler/density.rs"]
mod tests;
