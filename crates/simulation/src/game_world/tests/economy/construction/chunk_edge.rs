//! A unit pushed off a foundation across a chunk edge stays in the chunk
//! index its collision cell agrees with (#2375).
use super::*;
use aoe_core::ChunkCoord;

/// Every living unit sits in the chunk bucket of its own position.
fn assert_chunk_index_follows(world: &GameWorld) {
    for unit in world.units() {
        let chunk = ChunkCoord::from_position(unit.position);
        let index = world.lookup[&unit.id];
        assert_eq!(world.units[index].bucket, chunk, "{:?} bucket", unit.id);
        assert!(
            world
                .chunks
                .get(&chunk)
                .is_some_and(|ids| ids.contains(&unit.id)),
            "{:?} at {:?} missing from chunk {chunk:?}",
            unit.id,
            unit.position
        );
    }
}

#[test]
fn units_pushed_across_a_chunk_edge_stay_in_the_chunk_index() {
    // Tile rows 31 and 32 meet at the 32-tile chunk edge: a house on rows
    // 30-31 pushes a unit down over it, a house on rows 32-33 pushes up.
    let mut crossed = 0;
    for kind in [UnitKind::Villager, UnitKind::Governor] {
        for (house_row, unit_row) in [(30, 31), (32, 32), (30, 30), (32, 33)] {
            let (mut world, _, _) = village();
            let player = PlayerId(0);
            fixture::survey(&mut world, player, at(100, house_row), 8);
            let builder = villager_at(&mut world, 96, house_row);
            let spot = WorldPosition::from_tile_center(at(100, unit_row)).unwrap();
            let unit = world.spawn_kind(player, kind, spot).unwrap();
            let start = ChunkCoord::from_position(world.unit(unit).unwrap().position);
            let origin = at(100, house_row);
            world
                .issue_build(player, &[builder], BuildingKind::House, origin, false)
                .unwrap();
            for _ in 0..300 {
                world.advance();
                assert_chunk_index_follows(&world);
                let at = world.unit(unit).unwrap().position;
                crossed += usize::from(ChunkCoord::from_position(at) != start);
                let tile = at.tile_floor();
                let rect = TileRect::new(tile, aoe_core::TileCoord::new(tile.x + 1, tile.y + 1));
                assert!(
                    world.query(rect).0.iter().any(|u| u.id == unit),
                    "{kind:?} row {unit_row} missing from the placement query"
                );
            }
        }
    }
    assert!(crossed > 0, "no unit crossed the chunk edge");
}
