use super::*;

mod elevation_interpolation;
mod field_local_axes;
mod fishing;
mod generation_determinism;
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
