use crate::{
    ENVIRONMENT_PAGE_SAMPLES, ElevationPage, FieldPyramid, MapChunkGenerator, PotentialBiomePage,
    PreparedEnvironment, PyramidLevel, Ratio, WaterPage, ordered_biome_page_root,
    ordered_page_root, ordered_water_page_root,
};

fn levels(roots: [[u8; 32]; 2]) -> FieldPyramid {
    FieldPyramid {
        levels: vec![
            PyramidLevel {
                samples_per_axis: 2,
                ordered_page_root: roots[0],
            },
            PyramidLevel {
                samples_per_axis: 1,
                ordered_page_root: roots[1],
            },
        ],
    }
}

fn flat_elevation(spacing_mm: u64) -> (PreparedEnvironment, Vec<ElevationPage>) {
    let elevation = [
        ElevationPage {
            level: 0,
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            geographic_height_centimeters: vec![0; 4],
        },
        ElevationPage {
            level: 1,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            geographic_height_centimeters: vec![0],
        },
    ];

    let environment =
        PreparedEnvironment {
            samples_per_axis: 2,
            geographic_millimeters_per_sample: spacing_mm,
            page_samples: ENVIRONMENT_PAGE_SAMPLES,
            elevation: levels(elevation.each_ref().map(|page| {
                ordered_page_root(std::slice::from_ref(page)).expect("elevation root")
            })),
            water: None,
            vegetation: None,
            historical_land_use: None,
            hydrology_evidence: None,
        };
    (environment, elevation.into())
}

pub(super) fn collision_terrain() -> MapChunkGenerator {
    let (environment, pages) = flat_elevation(128_000);
    MapChunkGenerator::new([3; 32], 1, 128)
        .with_prepared_elevation(Ratio::new(1, 1).unwrap(), &environment, pages)
        .unwrap()
}

pub(super) fn flat_terrain_with_width(width: i32) -> MapChunkGenerator {
    with_coverage(width, [0; 4], 0, 28)
}

pub(super) fn enclosed_local_terrain() -> MapChunkGenerator {
    with_coverage(2, [0, 100, 100, 0], 50, 27)
}

fn with_coverage(width: i32, ocean: [u8; 4], overview: u8, biome_class: u8) -> MapChunkGenerator {
    let (mut environment, elevation) = flat_elevation(1_000);
    let water = [
        WaterPage {
            level: 0,
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            ocean_coverage_percent: ocean.into(),
            inland_coverage_percent: vec![0; 4],
        },
        WaterPage {
            level: 1,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            ocean_coverage_percent: vec![overview],
            inland_coverage_percent: vec![0],
        },
    ];
    let biome = [
        PotentialBiomePage {
            level: 0,
            x: 0,
            y: 0,
            width: 2,
            height: 2,
            potential_biome_class: vec![biome_class; 4],
        },
        PotentialBiomePage {
            level: 1,
            x: 0,
            y: 0,
            width: 1,
            height: 1,
            potential_biome_class: vec![biome_class],
        },
    ];
    environment.water = Some(levels(water.each_ref().map(|page| {
        ordered_water_page_root(std::slice::from_ref(page)).expect("water root")
    })));
    environment.vegetation =
        Some(levels(biome.each_ref().map(|page| {
            ordered_biome_page_root(std::slice::from_ref(page)).expect("biome root")
        })));
    MapChunkGenerator::new([0; 32], 0, width)
        .with_prepared_elevation(
            Ratio::new(1, 1).expect("compression"),
            &environment,
            elevation,
        )
        .expect("elevation")
        .with_prepared_water(&environment, water.into())
        .expect("water")
        .with_prepared_biomes(&environment, biome.into())
        .expect("biome")
}
