use super::*;

mod base_sampling;
mod elevation_interpolation;
mod field_local_axes;
mod fishing;
mod generation_determinism;
mod historical_field_axis;
mod lake_outline;
mod mountains;
mod rivers;
mod shore_band;
mod shoreline;
mod water_depth;

fn generator(seed: u64) -> MapChunkGenerator {
    MapChunkGenerator::new([3; 32], seed, 128)
}

#[test]
fn elevation_only_queries_match_composed_heights_and_preserve_cancellation() {
    let terrain = generator(4);
    for tile in [
        TileCoord::new(0, 0),
        TileCoord::new(63, 71),
        TileCoord::new(127, 127),
    ] {
        assert_eq!(
            terrain
                .geographic_height_at_with_cancel(tile, &|| false)
                .unwrap(),
            terrain
                .tile_at(tile)
                .map(|sample| sample.geographic_height_centimeters)
        );
    }
    assert_eq!(
        terrain
            .geographic_height_at_with_cancel(TileCoord::new(-1, 0), &|| false)
            .unwrap(),
        None
    );
    assert_eq!(
        terrain.geographic_height_at_with_cancel(TileCoord::new(0, 0), &|| true),
        Err(EnvironmentPageError::Cancelled)
    );
}

fn environment_with_typed_evidence() -> PreparedEnvironment {
    PreparedEnvironment {
        samples_per_axis: 2,
        geographic_millimeters_per_sample: 1_000,
        page_samples: crate::ENVIRONMENT_PAGE_SAMPLES,
        elevation: crate::FieldPyramid {
            levels: vec![
                crate::PyramidLevel {
                    samples_per_axis: 2,
                    ordered_page_root: [1; 32],
                },
                crate::PyramidLevel {
                    samples_per_axis: 1,
                    ordered_page_root: [2; 32],
                },
            ],
        },
        water: None,
        vegetation: None,
        historical_land_use: None,
        hydrology_evidence: Some(crate::HydrologyEvidenceIndex {
            samples_per_axis: 2,
            page_samples: crate::ENVIRONMENT_PAGE_SAMPLES,
            world_cover_year: crate::WORLD_COVER_OBSERVATION_YEAR,
            policy: crate::HydrologyWaterPolicy::HistoricalOverviewWithMappedNaturalWaterV1,
            hydrology_page_root: [3; 32],
            modern_land_cover_page_root: [4; 32],
            water_model: None,
        }),
    }
}

#[test]
fn public_vector_builders_reject_typed_evidence_without_its_pages() {
    let environment = environment_with_typed_evidence();
    let compression = Ratio {
        numerator: 1,
        denominator: 1,
    };

    assert!(matches!(
        generator(1).with_prepared_elevation(compression, &environment, Vec::new()),
        Err(EnvironmentError::InvalidIndex)
    ));
    assert!(matches!(
        generator(1).with_prepared_water(&environment, Vec::new()),
        Err(EnvironmentError::InvalidIndex)
    ));
    assert!(matches!(
        generator(1).with_prepared_biomes(&environment, Vec::new()),
        Err(EnvironmentError::InvalidIndex)
    ));
    assert!(matches!(
        generator(1).with_historical_land_use(&environment, Vec::new()),
        Err(EnvironmentError::InvalidIndex)
    ));
}

fn flat_generator(geography_key: [u8; 32], procedural_seed: u64) -> MapChunkGenerator {
    let elevation = ElevationPage {
        level: 0,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        geographic_height_centimeters: vec![0],
    };
    let water = WaterPage {
        level: 0,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        ocean_coverage_percent: vec![0],
        inland_coverage_percent: vec![0],
    };
    let biome = PotentialBiomePage {
        level: 0,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        potential_biome_class: vec![16],
    };
    let environment = PreparedEnvironment {
        samples_per_axis: 1,
        geographic_millimeters_per_sample: 1_000,
        page_samples: crate::ENVIRONMENT_PAGE_SAMPLES,
        elevation: crate::FieldPyramid {
            levels: vec![crate::PyramidLevel {
                samples_per_axis: 1,
                ordered_page_root: crate::ordered_page_root(std::slice::from_ref(&elevation))
                    .expect("elevation root"),
            }],
        },
        water: Some(crate::FieldPyramid {
            levels: vec![crate::PyramidLevel {
                samples_per_axis: 1,
                ordered_page_root: crate::ordered_water_page_root(std::slice::from_ref(&water))
                    .expect("water root"),
            }],
        }),
        vegetation: Some(crate::FieldPyramid {
            levels: vec![crate::PyramidLevel {
                samples_per_axis: 1,
                ordered_page_root: crate::ordered_biome_page_root(std::slice::from_ref(&biome))
                    .expect("biome root"),
            }],
        }),
        historical_land_use: None,

        hydrology_evidence: None,
    };
    MapChunkGenerator::new(geography_key, procedural_seed, 512)
        .with_prepared_elevation(
            Ratio {
                numerator: 1,
                denominator: 1,
            },
            &environment,
            vec![elevation],
        )
        .expect("flat elevation")
        .with_prepared_water(&environment, vec![water])
        .expect("flat water")
        .with_prepared_biomes(&environment, vec![biome])
        .expect("flat biome")
}

/// The tiles of one patch: its root and the offsets that follow it.
fn patch_members(root: TileCoord, count: usize) -> Vec<TileCoord> {
    super::resources::PATCH_OFFSETS[..count]
        .iter()
        .map(|&(dx, dy)| TileCoord::new(root.x + dx, root.y + dy))
        .collect()
}

#[test]
fn fixed_flat_gold_patch_accepts_open_member_with_three_thousand_two_hundred_pile() {
    let terrain = flat_generator([11; 32], 0);
    let detail_key = super::resources::detail_key(&terrain);
    // Gold patches in this window hold no blocked member, so only the open half
    // is checked here; the blocker half is in the stone test below.
    let found = (0..16)
        .flat_map(|y| (0..16).map(move |x| (x, y)))
        .find_map(|(x, y)| {
            let (root, _, count) =
                super::resources::patch_origin(detail_key, b"gold-patch-v2", x, y, 384, 192);
            assert!((2..=4).contains(&count), "gold patch of {count} tiles");
            patch_members(root, count).into_iter().find_map(|tile| {
                let node = terrain.object_at(tile)?;
                (node.kind == ResourceKind::Gold && node.initial_amount == 3_200)
                    .then_some((tile, node))
            })
        });
    let (open, node) = found.expect("a 2–4 tile gold patch holding a 3,200 pile");
    let sample = terrain.tile_at(open).expect("open patch tile");
    assert!(super::resources::candidate_unreserved(&terrain, open, sample).is_some());
    assert_eq!(node.kind, ResourceKind::Gold);
    assert_eq!(node.initial_amount, 3_200);
}

#[test]
fn fixed_flat_stone_patch_rejects_raw_resource_blockers() {
    // Stone patches hold 4–8 tiles, so this is the blocker half of the old
    // fixed-flat case: a member the candidate accepts but a raw resource blocks.
    let terrain = flat_generator([11; 32], 0);
    let detail_key = super::resources::detail_key(&terrain);
    let found = (0..16)
        .flat_map(|y| (0..16).map(move |x| (x, y)))
        .find_map(|(x, y)| {
            let (root, _, count) =
                super::resources::patch_origin(detail_key, b"stone-patch-v2", x, y, 192, 96);
            assert!((4..=8).contains(&count), "stone patch of {count} tiles");
            patch_members(root, count).into_iter().find(|&tile| {
                terrain.tile_at(tile).is_some_and(|sample| {
                    super::resources::candidate_unreserved(&terrain, tile, sample).is_some()
                }) && terrain.object_at(tile).is_none()
            })
        });
    let blocked = found.expect("a stone patch member blocked by a raw resource");
    assert!(terrain.object_at(blocked).is_none());
}

#[test]
fn chunks_are_order_independent_and_have_stable_shared_tiles() {
    let first = generator(1).chunk(0, 0).expect("fixture chunk");
    let second = generator(1).chunk(0, 0).expect("fixture chunk");
    assert_eq!(first, second);
    assert_eq!(
        generator(1).tile_at(TileCoord::new(31, 5)),
        generator(1)
            .chunk(0, 0)
            .expect("fixture chunk")
            .tiles
            .get(5 * 32 + 31)
            .copied()
    );
}

#[test]
fn procedural_seed_changes_objects_without_moving_relief() {
    let tile = TileCoord::new(13, 8);
    assert_eq!(
        generator(1)
            .tile_at(tile)
            .expect("tile")
            .geographic_height_centimeters,
        generator(2)
            .tile_at(tile)
            .expect("tile")
            .geographic_height_centimeters
    );
    let first = (0..4)
        .flat_map(|y| {
            (0..4).flat_map(move |x| generator(1).chunk(x, y).expect("fixture chunk").resources)
        })
        .collect::<Vec<_>>();
    let second = (0..4)
        .flat_map(|y| {
            (0..4).flat_map(move |x| generator(2).chunk(x, y).expect("fixture chunk").resources)
        })
        .collect::<Vec<_>>();
    assert_ne!(first, second);
}

#[test]
fn resources_have_one_collision_free_slot_per_tile() {
    let chunk = generator(1).chunk(0, 0).expect("fixture chunk");
    let mut ids = chunk
        .resources
        .iter()
        .map(|node| node.id)
        .collect::<Vec<_>>();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), chunk.resources.len());
}

#[test]
fn resources_are_stable_when_chunks_cross_boundaries_in_different_orders() {
    let terrain = generator(17);
    let coordinates = [(0, 0), (1, 0), (0, 1), (1, 1)];
    let mut forward = coordinates
        .into_iter()
        .flat_map(|(x, y)| terrain.chunk(x, y).expect("fixture chunk").resources)
        .collect::<Vec<_>>();
    let mut reverse = coordinates
        .into_iter()
        .rev()
        .flat_map(|(x, y)| terrain.chunk(x, y).expect("fixture chunk").resources)
        .collect::<Vec<_>>();
    forward.sort_by_key(|node| node.id);
    reverse.sort_by_key(|node| node.id);
    assert_eq!(forward, reverse);
}

#[test]
fn every_resource_has_an_unoccupied_adjacent_gathering_tile() {
    let terrain = generator(23);
    let mut nodes = Vec::new();
    for y in 0..4 {
        for x in 0..4 {
            nodes.extend(terrain.chunk(x, y).expect("fixture chunk").resources);
        }
    }
    let mut examined = 0;
    for node in nodes
        .into_iter()
        .filter(|node| node.kind != ResourceKind::Wood)
    {
        examined += 1;
        let neighbors = [
            TileCoord::new(node.tile.x - 1, node.tile.y),
            TileCoord::new(node.tile.x + 1, node.tile.y),
            TileCoord::new(node.tile.x, node.tile.y - 1),
            TileCoord::new(node.tile.x, node.tile.y + 1),
        ];
        assert!(neighbors.into_iter().any(|neighbor| {
            terrain.tile_at(neighbor).is_some_and(|sample| {
                let accessible = if node.object == ObjectKind::DeepFish {
                    matches!(sample.water, WaterKind::Lake | WaterKind::Ocean)
                        && sample.material != GroundMaterial::Ford
                } else {
                    sample.passable
                };
                accessible && terrain.object_at(neighbor).is_none()
            })
        }));
    }
    assert!(examined > 0);
}

#[test]
fn historical_land_use_clears_wood_without_creating_settlements() {
    let level_zero = HistoricalLandUsePage {
        level: 0,
        x: 0,
        y: 0,
        width: 2,
        height: 2,
        crop_percent: vec![100; 4],
        grazing_percent: vec![0; 4],
        population_pressure_per_square_kilometer: vec![u16::MAX; 4],
        coverage: Vec::new(),
    };
    let overview = HistoricalLandUsePage {
        level: 1,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        crop_percent: vec![100],
        grazing_percent: vec![0],
        population_pressure_per_square_kilometer: vec![u16::MAX],
        coverage: Vec::new(),
    };
    let environment = PreparedEnvironment {
        samples_per_axis: 2,
        geographic_millimeters_per_sample: 1_000,
        page_samples: crate::ENVIRONMENT_PAGE_SAMPLES,
        elevation: crate::FieldPyramid {
            levels: vec![
                crate::PyramidLevel {
                    samples_per_axis: 2,
                    ordered_page_root: [1; 32],
                },
                crate::PyramidLevel {
                    samples_per_axis: 1,
                    ordered_page_root: [2; 32],
                },
            ],
        },
        water: None,
        vegetation: None,
        historical_land_use: Some(crate::FieldPyramid {
            levels: vec![
                crate::PyramidLevel {
                    samples_per_axis: 2,
                    ordered_page_root: crate::ordered_land_use_page_root(std::slice::from_ref(
                        &level_zero,
                    ))
                    .expect("level-zero root"),
                },
                crate::PyramidLevel {
                    samples_per_axis: 1,
                    ordered_page_root: crate::ordered_land_use_page_root(std::slice::from_ref(
                        &overview,
                    ))
                    .expect("overview root"),
                },
            ],
        }),

        hydrology_evidence: None,
    };
    let natural = (0..4)
        .flat_map(|y| {
            (0..4).flat_map(move |x| generator(1).chunk(x, y).expect("fixture chunk").resources)
        })
        .collect::<Vec<_>>();
    assert!(natural.iter().any(|node| node.kind == ResourceKind::Wood));
    let cleared = generator(1)
        .with_historical_land_use(&environment, vec![level_zero, overview])
        .expect("prepared land use");
    let cleared = (0..4)
        .flat_map(|y| {
            let generator = cleared.clone();
            (0..4).flat_map(move |x| generator.chunk(x, y).expect("fixture chunk").resources)
        })
        .collect::<Vec<_>>();
    assert!(cleared.iter().all(|node| node.kind != ResourceKind::Wood));
}

#[test]
fn prepared_inland_coverage_creates_a_non_passable_lake() {
    let level_zero = crate::WaterPage {
        level: 0,
        x: 0,
        y: 0,
        width: 2,
        height: 2,
        ocean_coverage_percent: vec![0; 4],
        inland_coverage_percent: vec![100, 0, 0, 0],
    };
    let overview = crate::WaterPage {
        level: 1,
        x: 0,
        y: 0,
        width: 1,
        height: 1,
        ocean_coverage_percent: vec![0],
        inland_coverage_percent: vec![25],
    };
    let environment = PreparedEnvironment {
        samples_per_axis: 2,
        geographic_millimeters_per_sample: 1_000,
        page_samples: crate::ENVIRONMENT_PAGE_SAMPLES,
        elevation: crate::FieldPyramid {
            levels: vec![
                crate::PyramidLevel {
                    samples_per_axis: 2,
                    ordered_page_root: [1; 32],
                },
                crate::PyramidLevel {
                    samples_per_axis: 1,
                    ordered_page_root: [2; 32],
                },
            ],
        },
        water: Some(crate::FieldPyramid {
            levels: vec![
                crate::PyramidLevel {
                    samples_per_axis: 2,
                    ordered_page_root: crate::ordered_water_page_root(std::slice::from_ref(
                        &level_zero,
                    ))
                    .expect("level-zero root"),
                },
                crate::PyramidLevel {
                    samples_per_axis: 1,
                    ordered_page_root: crate::ordered_water_page_root(std::slice::from_ref(
                        &overview,
                    ))
                    .expect("overview root"),
                },
            ],
        }),
        vegetation: None,
        historical_land_use: None,

        hydrology_evidence: None,
    };
    let terrain = generator(1)
        .with_prepared_water(&environment, vec![level_zero, overview])
        .expect("prepared water");
    let tile = terrain.tile_at(TileCoord::new(0, 0)).expect("lake tile");
    assert_eq!(tile.water, WaterKind::Lake);
    assert_eq!(tile.water_provenance, Provenance::SourceDerived);
    assert!(!tile.passable);
    let dry = terrain
        .tile_at(TileCoord::new(127, 127))
        .expect("dry coverage tile");
    assert_eq!(dry.water, WaterKind::None);
    assert_eq!(dry.water_provenance, Provenance::SourceDerived);
    assert!(dry.passable);
}
