use aoe_map::MapRequest;
use std::f64::consts::{PI, TAU};

const EARTH_RADIUS_KM: f64 = 6_371.008_8;

/// Approximate physical land area from the Natural Earth ocean coverage.
/// The world grid needs equal-latitude strip areas. Regional grids use the
/// spherical azimuthal-equidistant area correction at each sample centre.
pub(super) fn land_area_km2(request: MapRequest, side_meters: u64, axis: u16, ocean: &[u8]) -> f64 {
    let axis = usize::from(axis);
    let axis_f64 = axis as f64;
    let spacing = side_meters as f64 / (1000.0 * axis_f64);
    let land_fraction = |coverage: u8| f64::from(100_u8.saturating_sub(coverage)) / 100.0;
    let mut land = 0.0;
    for (row, samples) in ocean.chunks_exact(axis).enumerate() {
        if request.is_whole_world() {
            let north = PI / 2.0 - PI * row as f64 / axis_f64;
            let south = north - PI / axis_f64;
            let area = EARTH_RADIUS_KM.powi(2) * (TAU / axis_f64) * (north.sin() - south.sin());
            land += area * samples.iter().copied().map(land_fraction).sum::<f64>();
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
                land += spacing * spacing * correction * land_fraction(coverage);
            }
        }
    }
    land
}

#[cfg(test)]
#[path = "../tests/sampler/density.rs"]
mod tests;
