use super::*;
use crate::biome::PreparedBiome;
use crate::water::PreparedWater;
use crate::{
    ElevationPage, EnvironmentPage, EnvironmentPageKey, FieldPyramid, PotentialBiomePage,
    PreparedEnvironment, PyramidLevel, Ratio, WaterPage,
};
use std::sync::Arc;

#[path = "tests/physical_queries.rs"]
mod physical_queries;

fn flat(seed: u64, width: i32) -> MapChunkGenerator {
    let mut generator = MapChunkGenerator::new([17; 32], seed, width);
    generator.elevation = Some(Arc::new(PreparedElevation {
        samples_per_axis: 1,
        compression: Ratio::new(30, 1).unwrap(),
        constant_height: None,
        pages: [(
            (0, 0),
            ElevationPage {
                level: 0,
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                geographic_height_centimeters: vec![100],
            },
        )]
        .into(),
    }));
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
                potential_biome_class: vec![14],
            },
        )]
        .into(),
    )));
    generator.water = Some(Arc::new(PreparedWater::new(
        1,
        [(
            (0, 0),
            WaterPage {
                level: 0,
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                ocean_coverage_percent: vec![0],
                inland_coverage_percent: vec![0],
            },
        )]
        .into(),
    )));
    generator
}

#[test]
fn starts_routes_history_and_resource_approaches_share_the_same_forest_mask() {
    let generator = flat(1, 256);
    let scene = generator
        .landscape_chunk_with_cancel(3, 3, &|| false)
        .unwrap();
    let mut starts = 0;
    for tile in &scene.tiles {
        let reservation = generator.landscape_reservations_at(tile.tile);
        if reservation.start || reservation.route {
            starts += 1;
            let appearance = tile.appearance;
            assert_eq!(
                (appearance.canopy_strength, appearance.floor_strength),
                (0, 0)
            );
            assert!(
                generator
                    .object_at_with_cancel(tile.tile, &|| false)
                    .unwrap()
                    .is_none()
            );
            assert!(!scene.decorations.iter().any(|d| d.tile == tile.tile));
        }
    }
    assert!(starts > 100);
    let mut cleared = generator;
    cleared.historical_land_use = Some(Arc::new(crate::land_use::HistoricalLandUse::new(
        1,
        [(
            (0, 0),
            crate::HistoricalLandUsePage {
                level: 0,
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                crop_percent: vec![100],
                grazing_percent: vec![0],
                population_pressure_per_square_kilometer: vec![0],
                coverage: Vec::new(),
            },
        )]
        .into(),
    )));
    let scene = cleared
        .landscape_chunk_with_cancel(0, 0, &|| false)
        .unwrap();
    assert!(scene.tiles.iter().all(|t| t.appearance.floor_strength == 0));
    assert!(
        scene
            .resources
            .iter()
            .all(|r| r.node.object != ObjectKind::Tree)
    );
    assert!(scene.decorations.is_empty());
    let point = cleared
        .landscape_point_with_cancel(TileCoord::new(100, 100), &|| false)
        .unwrap()
        .unwrap();
    assert_eq!(
        point.historical_land_use,
        crate::historical_parcels::LandUse::Crop
    );
}

#[derive(Debug)]
struct Provider {
    error: Option<EnvironmentPageError>,
}
impl crate::EnvironmentPageProvider for Provider {
    fn page(
        &self,
        key: EnvironmentPageKey,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Arc<EnvironmentPage>, EnvironmentPageError> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        if let Some(error) = self.error {
            return Err(error);
        }
        assert_eq!((key.level, key.x, key.y), (0, 0, 0));
        Ok(Arc::new(match key.layer {
            crate::PageLayer::Elevation => EnvironmentPage::Elevation(ElevationPage {
                level: 0,
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                geographic_height_centimeters: vec![100],
            }),
            crate::PageLayer::Vegetation => EnvironmentPage::Vegetation(PotentialBiomePage {
                level: 0,
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                potential_biome_class: vec![14],
            }),
            crate::PageLayer::Water => EnvironmentPage::Water(WaterPage {
                level: 0,
                x: 0,
                y: 0,
                width: 1,
                height: 1,
                ocean_coverage_percent: vec![0],
                inland_coverage_percent: vec![0],
            }),
            _ => panic!("unexpected source layer"),
        }))
    }
}
fn provider(error: Option<EnvironmentPageError>) -> MapChunkGenerator {
    let field = FieldPyramid {
        levels: vec![PyramidLevel {
            samples_per_axis: 1,
            ordered_page_root: [1; 32],
        }],
    };
    let environment = PreparedEnvironment {
        samples_per_axis: 1,
        elevation: field.clone(),
        vegetation: Some(field.clone()),
        water: Some(field),
        ..PreparedEnvironment::default()
    };
    let mut generator = flat(1, 256);
    generator.provider = Some(Arc::new(Provider { error }));
    generator.provider_environment = Some(Arc::new(environment));
    generator.provider_compression = Some(Ratio::new(30, 1).unwrap());
    generator
}
#[test]
fn source_provider_and_dense_dispatch_match_and_page_failures_never_fallback() {
    let dense = flat(1, 256);
    let source = provider(None);
    assert_eq!(
        source.landscape_chunk_with_cancel(0, 0, &|| false).unwrap(),
        dense.landscape_chunk_with_cancel(0, 0, &|| false).unwrap()
    );
    for error in [
        EnvironmentPageError::Missing,
        EnvironmentPageError::Corrupt,
        EnvironmentPageError::Cancelled,
    ] {
        let source = provider(Some(error));
        let tile = TileCoord::new(10, 10);
        assert_eq!(source.tile_at_with_cancel(tile, &|| false), Err(error));
        assert_eq!(source.object_at_with_cancel(tile, &|| false), Err(error));
        assert_eq!(source.chunk_with_cancel(0, 0, &|| false), Err(error));
        assert_eq!(
            source.landscape_chunk_with_cancel(0, 0, &|| false),
            Err(error)
        );
    }
    let source = provider(None);
    let tile = TileCoord::new(10, 10);
    assert_eq!(
        source.landscape_point_with_cancel(tile, &|| true),
        Err(EnvironmentPageError::Cancelled)
    );
    assert_eq!(
        source.object_at_with_cancel(tile, &|| true),
        Err(EnvironmentPageError::Cancelled)
    );
    assert_eq!(
        source.landscape_chunk_with_cancel(i32::MAX, 0, &|| false),
        Err(EnvironmentPageError::Invalid)
    );
    assert!(
        source
            .landscape_point_with_cancel(TileCoord::new(-1, 0), &|| false)
            .unwrap()
            .is_none()
    );
}

#[test]
fn query_workers_keep_identical_surfaces_with_independent_memos() {
    let generator = flat(7, 256);
    let worker = generator.fork_queries();
    assert!(!Arc::ptr_eq(
        &generator.river_queries,
        &worker.river_queries
    ));
    assert!(!Arc::ptr_eq(&generator.derived, &worker.derived));
    for at in [
        TileCoord::new(12, 18),
        TileCoord::new(128, 128),
        TileCoord::new(255, 255),
    ] {
        assert_eq!(
            generator.landscape_surface_with_cancel(at, &|| false),
            worker.landscape_surface_with_cancel(at, &|| false)
        );
    }
    assert_eq!(
        worker.landscape_surface_with_cancel(TileCoord::new(0, 0), &|| true),
        Err(EnvironmentPageError::Cancelled)
    );
}

#[path = "tests/cut.rs"]
mod cut_tests;
