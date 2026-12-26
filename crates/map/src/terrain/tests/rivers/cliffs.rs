use super::*;

#[test]
fn provider_cliff_cells_spare_blocking_channels_and_textured_banks() {
    // Ratio one: a 240 cm rise across roughly eight two-metre tiles is about fifteen percent.
    let generator = crossing_with_height(
        false,
        Some(&|x, _| (32 - x) * 240),
        vec![[130 * 256, -256, 130 * 256, 258 * 256, 6 * 256, 0, 259 * 256]],
    );
    let tiles = composed(&generator);
    let (mut rivers, mut fords, mut banks, mut cliffs) = (0, 0, 0, 0);
    for point in &tiles {
        let position = point.tile;
        if point.terrain.surface.is_cliff() {
            cliffs += 1;
        }
        if point.terrain.water == WaterKind::River {
            rivers += 1;
            fords += usize::from(point.terrain.material == GroundMaterial::Ford);
            assert!(!point.terrain.surface.is_cliff(), "channel {position:?}");
            assert!(
                generator
                    .cliff_piece_with_cancel(position, &|| false)
                    .unwrap()
                    .is_none()
            );
        } else if [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
            at(&tiles, position.x + dx, position.y + dy)
                .is_some_and(|neighbor| neighbor.terrain.water == WaterKind::River)
        }) {
            banks += 1;
            assert!(point.terrain.passable, "bank {position:?}");
            assert!(!point.terrain.surface.is_cliff(), "bank {position:?}");
            assert_eq!(
                point.terrain.material,
                GroundMaterial::Dirt,
                "bank {position:?}"
            );
            assert!(
                generator
                    .cliff_piece_with_cancel(position, &|| false)
                    .unwrap()
                    .is_none()
            );
        } else {
            continue;
        }
        assert_eq!(
            generator
                .landscape_point_with_cancel(position, &|| false)
                .unwrap()
                .unwrap()
                .tile,
            *point
        );
    }
    assert!(
        rivers > 1000 && fords > 100 && banks > 400 && cliffs > 50,
        "rivers={rivers}, fords={fords}, banks={banks}, cliffs={cliffs}"
    );
}

#[test]
fn dense_cliff_cells_keep_fallback_river_banks_open_and_textured() {
    let mut generator = super::super::mountains::relief(1, 9, |x, _| 1500 - (x - 8) * 432);
    generator.water = None;
    let (mut rivers, mut banks, mut cliffs) = (0, 0, 0);
    for cy in 12..24 {
        for cx in 10..23 {
            let chunk = generator
                .landscape_chunk_with_cancel(cx, cy, &|| false)
                .unwrap();
            for point in &chunk.tiles {
                let position = point.tile;
                cliffs += usize::from(point.terrain.surface.is_cliff());
                if point.terrain.water == WaterKind::River {
                    rivers += 1;
                    assert!(!point.terrain.surface.is_cliff());
                    assert!(
                        generator
                            .cliff_piece_with_cancel(position, &|| false)
                            .unwrap()
                            .is_none()
                    );
                } else if point.terrain.water == WaterKind::None
                    && [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dy)| {
                        generator
                            .base_water_with_cancel(
                                TileCoord::new(position.x + dx, position.y + dy),
                                &|| false,
                            )
                            .unwrap()
                            == Some(WaterKind::River)
                    })
                {
                    banks += 1;
                    assert!(point.terrain.passable, "bank {position:?}");
                    assert_eq!(
                        point.terrain.material,
                        GroundMaterial::Dirt,
                        "bank {position:?}"
                    );
                    assert!(!point.terrain.surface.is_cliff());
                    assert!(
                        generator
                            .cliff_piece_with_cancel(position, &|| false)
                            .unwrap()
                            .is_none()
                    );
                    assert_eq!(
                        generator
                            .landscape_point_with_cancel(position, &|| false)
                            .unwrap()
                            .unwrap()
                            .tile,
                        *point
                    );
                }
            }
        }
    }
    assert!(
        rivers > 100 && banks > 100 && cliffs > 100,
        "rivers={rivers}, banks={banks}, cliffs={cliffs}"
    );
}

#[test]
fn world_relief_keeps_the_river_its_crossings_and_the_coast_at_source_height() {
    let mut world = crossing_with_height(
        true,
        Some(&|_, _| 475_000),
        vec![[130 * 256, -256, 130 * 256, 258 * 256, 6 * 256, 0, 259 * 256]],
    )
    .with_world_latitudes();
    world.provider_compression = Some(Ratio::new(1_000, 1).unwrap());
    let (mut rivers, mut sea, mut banks, mut uplands) = (0, 0, 0, 0);
    for y in [2, 6, 7] {
        let chunk = world.landscape_chunk_with_cancel(4, y, &|| false).unwrap();
        for sample in chunk.tiles {
            let at = sample.tile;
            let source = world
                .base_physical_tile_with_cancel(at, &|| false)
                .unwrap()
                .unwrap();
            let tile = sample.terrain;
            assert_eq!(tile.water, source.water);
            let near_water = (-1..=1).any(|dx| {
                (-1..=1).any(|dy| {
                    let near = TileCoord::new(at.x + dx, at.y + dy);
                    world
                        .water_at_with_cancel(near, &|| false)
                        .unwrap()
                        .is_some_and(|kind| kind != WaterKind::None)
                })
            });
            if near_water {
                assert_eq!(tile.surface, source.surface);
                rivers += usize::from(tile.water == WaterKind::River);
                sea += usize::from(tile.water == WaterKind::Ocean);
                banks += usize::from(tile.water == WaterKind::None);
            } else {
                uplands += usize::from(tile.surface != source.surface);
            }
            if tile.water != WaterKind::None {
                assert_eq!(tile.passable, source.passable);
            }
            if at.x % 7 == 0 {
                assert_eq!(world.tile_at(at), Some(tile));
            }
        }
    }
    assert!(rivers > 0 && sea > 0 && banks > 0 && uplands > 0);
}
