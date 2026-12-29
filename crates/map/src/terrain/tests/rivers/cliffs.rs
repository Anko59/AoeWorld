use super::*;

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
