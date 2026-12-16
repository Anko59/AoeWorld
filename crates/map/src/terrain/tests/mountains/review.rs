use super::*;
use crate::terrain::{landscape, relief as cliff_relief};

fn reserved(generator: &MapChunkGenerator, tile: TileCoord) -> bool {
    landscape::starting_glade(generator, tile)
        || landscape::starting_connector_contains(generator, tile)
}

fn cell(anchor: TileCoord) -> impl Iterator<Item = TileCoord> {
    (-1..=1)
        .flat_map(move |dy| (-1..=1).map(move |dx| TileCoord::new(anchor.x + dx, anchor.y + dy)))
}

#[test]
fn reserved_cells_are_wholly_open_and_seed_changes_only_reserved_cells() {
    let first = plane(-432, 0);
    let mut second = first.clone();
    second.procedural_seed = 977;
    let mut boundary = 0;
    let mut pieces = 0;
    for y in (175..592).step_by(3) {
        for x in (175..592).step_by(3) {
            let anchor = TileCoord::new(x, y);
            let reservation = cell(anchor).any(|tile| reserved(&first, tile));
            let other_reservation = cell(anchor).any(|tile| reserved(&second, tile));
            boundary +=
                usize::from(reservation && !cell(anchor).all(|tile| reserved(&first, tile)));
            let piece = first.cliff_piece_with_cancel(anchor, &|| false).unwrap();
            pieces += usize::from(piece.is_some());
            if reservation {
                for tile in cell(anchor) {
                    assert!(
                        first
                            .cliff_piece_with_cancel(tile, &|| false)
                            .unwrap()
                            .is_none(),
                        "reserved cell {anchor:?}, tile {tile:?}"
                    );
                    assert!(
                        first.sample_base_tile(tile).passable,
                        "reserved cell stays open"
                    );
                }
            }
            if !reservation && !other_reservation {
                assert_eq!(
                    piece,
                    second.cliff_piece_with_cancel(anchor, &|| false).unwrap()
                );
            }
        }
    }
    assert!(boundary > 20 && pieces > 100);
}

#[test]
fn extreme_height_ramps_do_not_overflow_cliff_detection() {
    let generator = plane(-432, 0);
    let ratio = Ratio::new(1, 1).unwrap();
    let mut pieces = 0;
    for y in (601..631).step_by(3) {
        for x in (100..130).step_by(3) {
            let tile = TileCoord::new(x, y);
            let west = x - 1;
            let height =
                |cx: i32, _: i32| Ok::<_, ()>(if cx <= west { i32::MAX } else { i32::MIN });
            pieces += usize::from(
                cliff_relief::cliff_at(&generator, tile, ratio, &height)
                    .unwrap()
                    .is_some(),
            );
        }
    }
    assert!(pieces > 0, "extreme camera-facing contours still classify");
}

#[test]
fn a_flat_tile_inside_a_steep_contour_cell_has_the_same_piece() {
    let generator = plane(-432, 0);
    let ratio = Ratio::new(1, 1).unwrap();
    let mut pieces = 0;
    for y in (601..631).step_by(3) {
        for x in (100..130).step_by(3) {
            let height = |cx: i32, _: i32| Ok::<_, ()>(if cx < x { 900 } else { 0 });
            let steep =
                cliff_relief::cliff_at(&generator, TileCoord::new(x - 1, y), ratio, &height)
                    .unwrap();
            let flat = cliff_relief::cliff_at(&generator, TileCoord::new(x + 1, y), ratio, &height)
                .unwrap();
            assert_eq!(steep, flat, "eligibility belongs to the cell");
            pieces += usize::from(steep.is_some());
        }
    }
    assert!(pieces > 0);
}

#[test]
fn slopes_above_35_percent_remain_impassable_and_can_carry_faces() {
    let generator = plane(-1440, 0); // 50% source grade.
    let mut pieces = 0;
    for y in (601..631).step_by(3) {
        for x in (100..400).step_by(3) {
            let tile = TileCoord::new(x, y);
            assert!(is_cliff(generator.sample_base_tile(tile)));
            pieces += usize::from(
                generator
                    .cliff_piece_with_cancel(tile, &|| false)
                    .unwrap()
                    .is_some(),
            );
        }
    }
    assert!(pieces > 100, "steep terrain retains visible contour faces");
}

#[test]
fn one_wet_tile_rejects_the_whole_cliff_cell_in_dense_and_provider_queries() {
    use crate::{
        EnvironmentPage, EnvironmentPageError, EnvironmentPageKey, EnvironmentPageProvider,
        FieldPyramid, PyramidLevel,
    };
    use std::collections::BTreeMap;
    #[derive(Debug)]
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
    for (ocean, inland, expected) in [
        (100, 0, WaterKind::Ocean),
        (0, 100, WaterKind::Lake),
        (0, 30, WaterKind::Shallow),
        (0, 100, WaterKind::River),
    ] {
        let mut dense = plane(-432, 0);
        let wet = WaterPage {
            level: 0,
            x: 0,
            y: 0,
            width: 16,
            height: 16,
            ocean_coverage_percent: (0..256)
                .map(|i| if i % 16 < 4 { ocean } else { 0 })
                .collect(),
            inland_coverage_percent: (0..256)
                .map(|i| if i % 16 < 4 { inland } else { 0 })
                .collect(),
        };
        dense.water = Some(Arc::new(PreparedWater::new(
            16,
            [((0, 0), wet.clone())].into(),
        )));
        // A mapped river is a separate physical-water fixture. Its categorical
        // layer is dry so lake priority is exercised by the Lake case, not
        // contradicted by the River case.
        let mut wet = wet;
        if expected == WaterKind::River {
            wet.inland_coverage_percent.fill(0);
        }
        let elevation = dense
            .elevation
            .as_ref()
            .unwrap()
            .pages
            .values()
            .next()
            .unwrap()
            .clone();
        let pyramid = |root| FieldPyramid {
            levels: vec![PyramidLevel {
                samples_per_axis: 16,
                ordered_page_root: root,
            }],
        };
        let mut environment = PreparedEnvironment {
            samples_per_axis: 16,
            geographic_millimeters_per_sample: 2_880_000,
            elevation: pyramid(crate::ordered_page_root(std::slice::from_ref(&elevation)).unwrap()),
            water: Some(pyramid(
                crate::ordered_water_page_root(std::slice::from_ref(&wet)).unwrap(),
            )),
            ..PreparedEnvironment::default()
        };
        let mut pages: BTreeMap<_, _> = [
            EnvironmentPage::Elevation(elevation),
            EnvironmentPage::Water(wet),
        ]
        .into_iter()
        .map(|page| (page.key(), Arc::new(page)))
        .collect();
        if expected == WaterKind::River {
            let kind: Vec<_> = (0..256)
                .map(|i| {
                    if i % 16 < 4 {
                        crate::HydrologyKind::River as u8
                    } else {
                        crate::HydrologyKind::NoEvidence as u8
                    }
                })
                .collect();
            let hydrology = crate::HydrologyEvidencePage {
                level: 0,
                x: 0,
                y: 0,
                width: 16,
                height: 16,
                method: kind
                    .iter()
                    .map(|kind| {
                        if *kind == crate::HydrologyKind::River as u8 {
                            crate::HydrologyEvidenceMethod::HydroRiversBufferedCorridor as u8
                        } else {
                            crate::HydrologyEvidenceMethod::None as u8
                        }
                    })
                    .collect(),
                water_model: Some(crate::HydrologyWaterModelPage {
                    kind: kind.clone(),
                    surface_level_centimeters: vec![None; 256],
                    flow_direction: vec![crate::WaterFlowDirection::Unknown as u8; 256],
                    provenance: vec![crate::WaterModelProvenance::EvidenceOnly as u8; 256],
                }),
                kind,
                river_segments: vec![crate::RiverSegment {
                    start: [175 * 256, 0],
                    end: [175 * 256, SIDE * 256],
                    width_units: 6 * 256,
                    station_start: 0,
                    station_end: i64::from(SIDE * 256),
                    source_delta: [0, SIDE * 256],
                    source_station_delta: i64::from(SIDE * 256),
                }],
            };
            let cover = crate::ModernLandCoverPage {
                level: 0,
                x: 0,
                y: 0,
                width: 16,
                height: 16,
                worldcover_class: vec![10; 256],
            };
            environment.hydrology_evidence = Some(crate::HydrologyEvidenceIndex {
                samples_per_axis: 16,
                page_samples: crate::ENVIRONMENT_PAGE_SAMPLES,
                world_cover_year: crate::WORLD_COVER_OBSERVATION_YEAR,
                policy: crate::HydrologyWaterPolicy::HistoricalOverviewWithMappedNaturalWaterV1,
                hydrology_page_root: crate::ordered_hydrology_page_root(std::slice::from_ref(
                    &hydrology,
                ))
                .unwrap(),
                modern_land_cover_page_root: crate::ordered_modern_land_cover_page_root(
                    std::slice::from_ref(&cover),
                )
                .unwrap(),
                water_model: Some(crate::HydrologyWaterModelIndex {
                    model_version: crate::HYDROLOGY_WATER_MODEL_VERSION,
                    samples_per_axis: 16,
                    target_year_ce: crate::WATER_CORRECTION_TARGET_YEAR_CE,
                    correction_document: crate::WaterCorrectionDocument::empty(
                        crate::MapRequest::default(),
                        16,
                    )
                    .unwrap(),
                }),
            });
            for page in [
                EnvironmentPage::HydrologyEvidence(hydrology),
                EnvironmentPage::ModernLandCover(cover),
            ] {
                pages.insert(page.key(), Arc::new(page));
            }
        }
        let mut provider = dense.clone();
        provider.provider = Some(Arc::new(Pages(pages)));
        provider.provider_environment = Some(Arc::new(environment));
        provider.provider_compression = Some(Ratio::new(30, 1).unwrap());
        for generator in [&dense, &provider] {
            if expected == WaterKind::River && generator.provider.is_none() {
                continue;
            }
            let mut mixed = 0;
            for y in (601..661).step_by(3) {
                for x in (160..220).step_by(3) {
                    let anchor = TileCoord::new(x, y);
                    let waters = cell(anchor)
                        .map(|tile| {
                            generator
                                .base_water_with_cancel(tile, &|| false)
                                .unwrap()
                                .unwrap()
                        })
                        .collect::<Vec<_>>();
                    if waters.contains(&expected) {
                        mixed += usize::from(waters.contains(&WaterKind::None));
                        for tile in cell(anchor) {
                            assert!(
                                generator
                                    .cliff_piece_with_cancel(tile, &|| false)
                                    .unwrap()
                                    .is_none(),
                                "wet cell {anchor:?}, {expected:?}"
                            );
                            let point = generator
                                .landscape_point_with_cancel(tile, &|| false)
                                .unwrap()
                                .unwrap();
                            assert!(
                                !point
                                    .decoration
                                    .is_some_and(|d| d.family == DecorationFamily::Cliff)
                            );
                        }
                    }
                }
            }
            assert!(mixed > 0, "shore fixture crosses cell boundaries");
        }
    }
}

#[test]
fn water_tiles_are_flat_at_one_surface_level_whatever_the_bathymetry() {
    use crate::water::PreparedWater;
    // Steep bathymetry: 2,000 m of descent per elevation sample, so each
    // tile's geographic corners span several game levels.
    let mut generator = relief(1, 13, |x, _y| -36_000 - x * 2_000);
    let wet = |ocean: u8, inland: u8| WaterPage {
        level: 0,
        x: 0,
        y: 0,
        width: 16,
        height: 16,
        ocean_coverage_percent: (0..256)
            .map(|i| if i % 16 < 4 { ocean } else { 0 })
            .collect(),
        inland_coverage_percent: (0..256)
            .map(|i| {
                if i % 16 >= 4 && i % 16 < 12 {
                    inland
                } else {
                    0
                }
            })
            .collect(),
    };
    generator.water = Some(Arc::new(PreparedWater::new(
        16,
        [((0, 0), wet(100, 30))].into(),
    )));
    let mut levels = Vec::new();
    for y in (8..400).step_by(7) {
        for x in (8..400).step_by(7) {
            let tile = generator.sample_base_tile(TileCoord::new(x, y));
            if tile.water == WaterKind::None {
                continue;
            }
            let corners = tile.surface.corner_game_height_levels;
            assert!(
                corners.windows(2).all(|pair| pair[0] == pair[1]),
                "water tile at {x},{y} is terraced: {corners:?}"
            );
            assert_eq!(
                tile.surface.kind,
                crate::SurfaceKind::Plateau,
                "water tile at {x},{y} carries a {} surface",
                "stepped"
            );
            assert!(!tile.surface.is_cliff(), "water tile is a cliff at {x},{y}");
            if tile.water == WaterKind::Ocean {
                levels.push(corners[0]);
            }
        }
    }
    assert!(!levels.is_empty(), "fixture has ocean tiles");
    assert!(
        levels.windows(2).all(|pair| pair[0] == pair[1]),
        "adjacent ocean tiles take different surface levels: {levels:?}"
    );
    assert_eq!(levels[0], 0, "the ocean surface is level zero");
}
