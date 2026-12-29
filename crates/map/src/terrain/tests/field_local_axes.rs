use super::super::*;
use crate::{
    EnvironmentPage, EnvironmentPageKey, FieldPyramid, MapPackage, MapPackageError, MapRequest,
    PageLayer, PyramidLevel,
};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
struct Pages(BTreeMap<EnvironmentPageKey, Arc<EnvironmentPage>>);

impl EnvironmentPageProvider for Pages {
    fn page(
        &self,
        key: EnvironmentPageKey,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Arc<EnvironmentPage>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        self.0
            .get(&key)
            .cloned()
            .ok_or(EnvironmentPageError::Missing)
    }
}

fn field(axis: u16, layer: PageLayer, pages: &mut Pages) -> FieldPyramid {
    let mut levels = Vec::new();
    let mut samples = axis;
    loop {
        let level = levels.len() as u8;
        let mut hashes = Vec::new();
        for y in 0..samples.div_ceil(64) {
            for x in 0..samples.div_ceil(64) {
                let width = (samples - x * 64).min(64) as u8;
                let height = (samples - y * 64).min(64) as u8;
                let count = usize::from(width) * usize::from(height);
                let values = (0..count)
                    .map(|index| {
                        let sx = x * 64 + index as u16 % u16::from(width);
                        let sy = y * 64 + index as u16 / u16::from(width);
                        (sx + sy) % 3
                    })
                    .collect::<Vec<_>>();
                let page = match layer {
                    PageLayer::Elevation => EnvironmentPage::Elevation(ElevationPage {
                        level,
                        x,
                        y,
                        width,
                        height,
                        geographic_height_centimeters: vec![100; count],
                    }),
                    PageLayer::Water => EnvironmentPage::Water(WaterPage {
                        level,
                        x,
                        y,
                        width,
                        height,
                        ocean_coverage_percent: vec![0; count],
                        inland_coverage_percent: values.iter().map(|v| (*v * 50) as u8).collect(),
                    }),
                    PageLayer::Vegetation => EnvironmentPage::Vegetation(PotentialBiomePage {
                        level,
                        x,
                        y,
                        width,
                        height,
                        potential_biome_class: values.iter().map(|v| (*v * 4) as u8).collect(),
                    }),
                    PageLayer::HistoricalLandUse => {
                        EnvironmentPage::HistoricalLandUse(HistoricalLandUsePage {
                            level,
                            x,
                            y,
                            width,
                            height,
                            crop_percent: values.iter().map(|v| (*v * 10) as u8).collect(),
                            grazing_percent: vec![0; count],
                            population_pressure_per_square_kilometer: vec![0; count],
                            coverage: Vec::new(),
                        })
                    }
                    _ => unreachable!(),
                };
                hashes.push(page.content_hash().unwrap());
                pages.0.insert(page.key(), Arc::new(page));
            }
        }
        let mut root = crate::PageRootBuilder::new(layer, hashes.len()).unwrap();
        for hash in hashes {
            root.push(hash).unwrap();
        }
        levels.push(PyramidLevel {
            samples_per_axis: samples,
            ordered_page_root: root.finish().unwrap(),
        });
        if samples == 1 {
            break;
        }
        samples = samples.div_ceil(2);
    }
    FieldPyramid { levels }
}

fn fixture(axes: [u16; 4]) -> (MapPackage, Pages) {
    let mut pages = Pages::default();
    let environment = PreparedEnvironment {
        samples_per_axis: axes[0],
        geographic_millimeters_per_sample: 1_000,
        page_samples: crate::ENVIRONMENT_PAGE_SAMPLES,
        elevation: field(axes[0], PageLayer::Elevation, &mut pages),
        vegetation: Some(field(axes[1], PageLayer::Vegetation, &mut pages)),
        water: Some(field(axes[2], PageLayer::Water, &mut pages)),
        historical_land_use: Some(field(axes[3], PageLayer::HistoricalLandUse, &mut pages)),
        hydrology_evidence: None,
    };
    let package = package(environment).unwrap();
    (package, pages)
}

fn package(environment: PreparedEnvironment) -> Result<MapPackage, MapPackageError> {
    MapPackage::with_prepared_environment(
        1,
        MapRequest {
            requested_side_meters: 512,
            compression: Ratio::new(1, 1).unwrap(),
            ..MapRequest::default()
        },
        Vec::new(),
        crate::ProjectionMetadata::default(),
        crate::EnvironmentalProvenance::default(),
        environment,
    )
}

fn dense(package: &MapPackage, pages: &Pages) -> MapChunkGenerator {
    let mut elevation = Vec::new();
    let mut water = Vec::new();
    let mut biome = Vec::new();
    let mut history = Vec::new();
    for page in pages.0.values() {
        match page.as_ref() {
            EnvironmentPage::Elevation(page) => elevation.push(page.clone()),
            EnvironmentPage::Water(page) => water.push(page.clone()),
            EnvironmentPage::Vegetation(page) => biome.push(page.clone()),
            EnvironmentPage::HistoricalLandUse(page) => history.push(page.clone()),
            _ => unreachable!(),
        }
    }
    package
        .generator_with_environment(elevation, water, biome, history)
        .unwrap()
}

#[test]
fn field_local_dense_and_provider_base_samples_match_edges_and_boundaries() {
    for axes in [[128, 32, 64, 16], [129, 65, 67, 17], [1024, 128, 128, 1024]] {
        let (package, pages) = fixture(axes);
        let dense = dense(&package, &pages);
        let lazy = package
            .generator_with_page_provider(Arc::new(pages))
            .unwrap();
        let nodata = TileCoord::new(0, 0);
        // Class 0 at the corner takes its first usable neighbor, class 4
        // (Woodland), while retaining exact fallback provenance on both paths.
        for base in [
            dense.sample_base_tile(nodata),
            provider::sample_base_tile(&lazy, nodata, &|| false).unwrap(),
        ] {
            assert_eq!(
                (base.biome, base.vegetation_provenance),
                (Biome::Woodland, Provenance::Fallback),
                "axes {axes:?}: filled vegetation at {nodata:?}"
            );
        }
        // Water at the corner is shaped from its neighbors, identically on
        // both paths.
        assert_eq!(
            dense.sample_base_tile(nodata).water,
            provider::sample_base_tile(&lazy, nodata, &|| false)
                .unwrap()
                .water
        );
        let edge = dense.width_tiles - 1;
        for y in [0, 1, 31, 32, 63, 64, edge] {
            for x in [0, 1, 31, 32, 63, 64, edge] {
                let tile = TileCoord::new(x, y);
                assert_eq!(
                    dense.sample_base_tile(tile),
                    provider::sample_base_tile(&lazy, tile, &|| false).unwrap(),
                    "axes {axes:?}, tile {tile:?}"
                );
                let history = dense
                    .historical_land_use
                    .as_ref()
                    .unwrap()
                    .at_observation(tile, dense.width_tiles)
                    .unwrap();
                let observed =
                    provider::sample_land_use_observation(&lazy, axes[3], tile, &|| false)
                        .unwrap()
                        .unwrap();
                assert_eq!(history.crop_percent, observed.crop_percent);
            }
        }
        for tile in [
            TileCoord::new(-1, 0),
            TileCoord::new(0, -1),
            TileCoord::new(edge + 1, 0),
        ] {
            assert_eq!(dense.tile_at_with_cancel(tile, &|| false), Ok(None));
            assert_eq!(lazy.tile_at_with_cancel(tile, &|| false), Ok(None));
        }
        assert_eq!(
            provider::sample_base_tile(&lazy, TileCoord::new(0, 0), &|| true),
            Err(EnvironmentPageError::Cancelled)
        );
    }
}

#[test]
fn eager_field_page_grids_still_reject_missing_duplicate_and_outside_pages() {
    let (package, pages) = fixture([128, 32, 64, 16]);
    let water = pages
        .0
        .values()
        .filter_map(|page| match page.as_ref() {
            EnvironmentPage::Water(page) => Some(page.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    for corruption in 0..3 {
        let mut invalid = water.clone();
        match corruption {
            0 => {
                invalid.pop();
            }
            1 => invalid.push(invalid[0].clone()),
            _ => invalid[0].x = 1,
        }
        assert!(
            package
                .generator()
                .with_prepared_water(&package.environment, invalid)
                .is_err()
        );
    }
}

#[test]
fn missing_field_pages_never_silently_fall_back() {
    let (package, pages) = fixture([128, 32, 64, 16]);
    for layer in [
        PageLayer::Elevation,
        PageLayer::Water,
        PageLayer::Vegetation,
        PageLayer::HistoricalLandUse,
    ] {
        let mut missing = pages.clone();
        missing.0.remove(&EnvironmentPageKey {
            layer,
            level: 0,
            x: 0,
            y: 0,
        });
        let lazy = package
            .generator_with_page_provider(Arc::new(missing))
            .unwrap();
        let tile = TileCoord::new(0, 0);
        let result = if layer == PageLayer::HistoricalLandUse {
            provider::sample_land_use_observation(&lazy, 16, tile, &|| false).map(|_| ())
        } else {
            provider::sample_base_tile(&lazy, tile, &|| false).map(|_| ())
        };
        assert_eq!(result, Err(EnvironmentPageError::Missing));
    }
}
