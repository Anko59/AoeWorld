use super::*;
use aoe_core::{Seed, WorldConfig};
use std::collections::BTreeSet;

#[test]
fn a_dense_office_barrier_map_uses_one_bit_per_cell() {
    let world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let bounds = TileRect::from_xywh(9, 17, 72, 81);
    let origin = TileRect::from_xywh(48, 48, 3, 3);
    let key = TerrainKey::new(&world, PlayerId(0), origin, bounds).with_barriers(tiles(bounds));
    let cells = (bounds.width() * bounds.height()) as usize;
    assert_eq!(key.barriers.len(), cells.div_ceil(u64::BITS as usize));
    assert!(key.barrier_slots().eq(0..cells));
}

#[test]
fn the_walking_fog_scan_matches_point_sight_across_chunk_edges() {
    let mut world = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let player = PlayerId(0);
    let bounds = TileRect::from_xywh(29, 27, 38, 40);
    let origin = TileRect::from_xywh(55, 48, 3, 3);
    let wall = TileCoord::new(33, 32);
    let observer = world.allocate_entity_id().unwrap();
    crate::game_world::tests::economy::fixture::survey(&mut world, player, wall, 13);
    world.update_observer(observer, Some((player, TileCoord::new(65, 64), 8)));

    let check = |world: &GameWorld, viewer| {
        let expected = tiles(bounds)
            .filter(|&tile| world.visibility(viewer, tile) == crate::TileVisibility::Unexplored)
            .collect::<BTreeSet<_>>();
        let mut actual = BTreeSet::new();
        world.for_each_unexplored(viewer, bounds, |tile| assert!(actual.insert(tile)));
        assert_eq!(actual, expected);

        let terrain = TerrainKey::new(world, viewer, origin, bounds)
            .with_barriers([wall])
            .within_explored(world, viewer);
        let expected = expected
            .into_iter()
            .filter(|&tile| !origin.contains(tile))
            .chain([wall])
            .map(|tile| local_index(bounds, tile))
            .collect::<BTreeSet<_>>();
        assert!(terrain.barrier_slots().eq(expected));
    };

    check(&world, player);
    check(&world, PlayerId(1));
    world.set_fog_disabled(true);
    check(&world, player);
}
