use super::*;
use crate::terrain::{ELEVATION_LEVEL_CENTIMETERS, compression_fallback, surface};

#[test]
fn modeled_ocean_level_takes_precedence_over_default_sea_level() {
    let compression = compression_fallback();
    let mut surface = surface::from_heights([-300, -100, -500, -200], compression);
    let mut level = -1;
    let mut water = WaterKind::None;
    apply_to_tile(
        Some((
            HydrologyKind::Ocean,
            Some(3 * ELEVATION_LEVEL_CENTIMETERS),
            WaterModelProvenance::ModelledOceanSurface,
        )),
        compression,
        &mut water,
        &mut level,
        &mut surface,
        &mut Provenance::SourceDerived,
    );
    assert_eq!(water, WaterKind::Ocean);
    assert_eq!(level, 3);
    assert_eq!(surface.corner_game_height_levels, [3; 4]);
}
