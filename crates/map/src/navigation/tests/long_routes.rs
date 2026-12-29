use super::*;
use crate::{
    ENVIRONMENT_PAGE_SAMPLES, ElevationPage, FieldPyramid, PotentialBiomePage, PreparedEnvironment,
    PyramidLevel, Ratio, RoutePlanner, RoutePlannerPoll, WaterPage, ordered_biome_page_root,
    ordered_page_root, ordered_water_page_root,
};

pub(crate) fn flat_terrain_with_water_wall(
    width: i32,
    wall_x: i32,
    gap_y: i32,
) -> MapChunkGenerator {
    let mut elevation_pages = Vec::new();
    let mut elevation_levels = Vec::new();
    let mut water_pages = Vec::new();
    let mut water_levels = Vec::new();
    let mut biome_pages = Vec::new();
    let mut biome_levels = Vec::new();
    let mut axis = width.min(64) as u16;
    let mut level = 0_u8;
    loop {
        let side = axis as u8;
        let sample_count = usize::from(axis) * usize::from(axis);
        let elevation = ElevationPage {
            level,
            x: 0,
            y: 0,
            width: side,
            height: side,
            geographic_height_centimeters: vec![0; sample_count],
        };
        elevation_levels.push(PyramidLevel {
            samples_per_axis: axis,
            ordered_page_root: ordered_page_root(std::slice::from_ref(&elevation))
                .expect("elevation root"),
        });
        elevation_pages.push(elevation);

        let mut ocean = vec![0; sample_count];
        if level == 0 && wall_x >= 0 {
            for y in 0..i32::from(axis) {
                if y != gap_y {
                    ocean[(y * i32::from(axis) + wall_x) as usize] = 100;
                }
            }
        }
        let water = WaterPage {
            level,
            x: 0,
            y: 0,
            width: side,
            height: side,
            ocean_coverage_percent: ocean,
            inland_coverage_percent: vec![0; sample_count],
        };
        water_levels.push(PyramidLevel {
            samples_per_axis: axis,
            ordered_page_root: ordered_water_page_root(std::slice::from_ref(&water))
                .expect("water root"),
        });
        water_pages.push(water);

        let biome = PotentialBiomePage {
            level,
            x: 0,
            y: 0,
            width: side,
            height: side,
            potential_biome_class: vec![28; sample_count],
        };
        biome_levels.push(PyramidLevel {
            samples_per_axis: axis,
            ordered_page_root: ordered_biome_page_root(std::slice::from_ref(&biome))
                .expect("biome root"),
        });
        biome_pages.push(biome);
        if axis == 1 {
            break;
        }
        axis = axis.div_ceil(2);
        level += 1;
    }
    let environment = PreparedEnvironment {
        samples_per_axis: width.min(64) as u16,
        geographic_millimeters_per_sample: 1_000,
        page_samples: ENVIRONMENT_PAGE_SAMPLES,
        elevation: FieldPyramid {
            levels: elevation_levels,
        },
        water: Some(FieldPyramid {
            levels: water_levels,
        }),
        vegetation: Some(FieldPyramid {
            levels: biome_levels,
        }),
        historical_land_use: None,
        hydrology_evidence: None,
    };
    MapChunkGenerator::new([0; 32], 0, width)
        .with_prepared_elevation(
            Ratio::new(1, 1).expect("compression"),
            &environment,
            elevation_pages,
        )
        .expect("flat elevation")
        .with_prepared_water(&environment, water_pages)
        .expect("wall coverage")
        .with_prepared_biomes(&environment, biome_pages)
        .expect("barren biome")
}

#[path = "far_orders.rs"]
mod far_orders_tests;
