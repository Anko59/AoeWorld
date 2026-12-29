//! The real-world forest signal and the vegetation nodata fill behind it.

use super::*;
use crate::PotentialBiomePage;
use crate::biome::PreparedBiome;

/// Temperate potential forest everywhere; the west half of the map is
/// year-600 farmland (45% crop, 10% grazing), the east half untouched.
fn split_country(width: i32) -> MapChunkGenerator {
    let mut generator = MapChunkGenerator::new([41; 32], 9, width);
    generator.biome = Some(Arc::new(PreparedBiome::new(
        1,
        [(
            (0, 0),
            PotentialBiomePage {
                level: 0,
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                potential_biome_class: vec![13],
            },
        )]
        .into(),
    )));
    let page = HistoricalLandUsePage {
        level: 0,
        x: 0,
        y: 0,
        width: 2,
        height: 2,
        crop_percent: vec![45, 0, 45, 0],
        grazing_percent: vec![10, 0, 10, 0],
        population_pressure_per_square_kilometer: vec![20, 0, 20, 0],
        coverage: Vec::new(),
    };
    generator.historical_land_use =
        Some(Arc::new(HistoricalLandUse::new(2, [((0, 0), page)].into())));
    generator
}

#[test]
fn farmed_country_is_open_and_untouched_country_holds_large_forests() {
    let generator = split_country(1_536);
    assert!(generator.landscape_cell_wildness(1, 3, &|| false).unwrap() < 200);
    assert_eq!(
        generator.landscape_cell_wildness(6, 3, &|| false).unwrap(),
        1000
    );
    assert_eq!(
        generator.landscape_cell_wildness(1, 3, &|| true),
        Err(EnvironmentPageError::Cancelled)
    );
    // Cells outside the map have no probe and therefore no forest signal.
    assert_eq!(
        generator.landscape_cell_wildness(-2, 3, &|| false).unwrap(),
        0
    );
    let (mut canopy, mut openings) = ([0usize; 2], [0usize; 2]);
    for y in (384..1_152).step_by(3) {
        for x in (0..1_536).step_by(3) {
            if (576..960).contains(&x) {
                continue;
            }
            let side = usize::from(x >= 960);
            let point = generator
                .landscape_point_with_cancel(TileCoord::new(x, y), &|| false)
                .unwrap()
                .unwrap();
            canopy[side] += usize::from(point.tile.appearance.canopy_strength > 0);
            let sample = generator
                .evaluate_landscape_with_cancel(
                    TileCoord::new(x, y),
                    crate::LandscapePolicy {
                        wildness_per_thousand: None,
                        support_per_thousand: 1000,
                    },
                    &|_| crate::landscape_ecology::Reservations::default(),
                    &|| false,
                )
                .unwrap()
                .unwrap();
            openings[side] +=
                usize::from(sample.density.opening != crate::landscape_patches::Opening::None);
        }
    }
    let samples = 256 * 192;
    eprintln!("canopy={canopy:?} openings={openings:?} of {samples}");
    assert!(canopy[0] * 100 <= 7 * samples, "farmland stays open");
    assert!(
        canopy[1] * 100 >= 25 * samples,
        "untouched country is forested"
    );
    assert_eq!(openings[0], 0, "no glade or path outside large forests");
    assert!(openings[1] > 500, "large forests carry glades and paths");
}
