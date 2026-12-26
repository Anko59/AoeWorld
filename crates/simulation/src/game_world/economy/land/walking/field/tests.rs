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

#[test]
fn a_field_patched_as_ground_is_explored_matches_a_whole_build() {
    let mut world = crate::game_world::terrain_fixtures::build("river").world;
    let player = PlayerId(0);
    let origin = TileRect::from_xywh(20, 35, 4, 4);
    let bounds = Field::bounds(&world, origin);
    let key = |world: &GameWorld| {
        TerrainKey::new(world, player, origin, bounds).within_explored(world, player)
    };
    let survey = crate::game_world::tests::economy::fixture::survey;
    survey(&mut world, player, TileCoord::new(22, 37), 6);
    let mut field = Field::new(&world, key(&world)).unwrap();
    for (x, y, radius) in [(30, 37, 5), (36, 30, 7), (22, 50, 4), (45, 45, 9)] {
        survey(&mut world, player, TileCoord::new(x, y), radius);
        let patched = Field::patched(&world, key(&world), &field)
            .unwrap_or_else(|_| panic!("exploring near ({x}, {y}) needed a whole build"))
            .unwrap();
        let whole = Field::new(&world, key(&world)).unwrap();
        assert_eq!(patched.ground, whole.ground, "ground after ({x}, {y})");
        assert_eq!(patched.costs, whole.costs, "costs after ({x}, {y})");
        field = patched;
    }
}

#[test]
fn a_finished_guide_keeps_only_costs_even_with_barriers() {
    let world = GameWorld::new(WorldConfig::new(128, 128, Seed(7)).unwrap()).unwrap();
    let bounds = TileRect::from_xywh(9, 17, 72, 81);
    let origin = TileRect::from_xywh(48, 48, 3, 3);
    let wall = TileCoord::new(44, 44);
    let key = TerrainKey::new(&world, PlayerId(0), origin, bounds).with_barriers([wall]);
    let field = Field::new(&world, key).unwrap();
    let before: Vec<_> = tiles(bounds).map(|t| field.cost(t)).collect();
    let total = &world.economy.walking.guide_bytes;
    let guide = std::sync::Arc::new(field.into_guide(total));
    let bytes = before.len() + before.len().div_ceil(64) * 8;
    assert_eq!(world.retained_memory_bytes()["guide_costs"], bytes);
    assert!(tiles(bounds).map(|t| guide.cost(t)).eq(before));
    assert_eq!(guide.cost(bounds.max), None);
    let held = guide.clone();
    drop(guide);
    assert_eq!(world.retained_memory_bytes()["guide_costs"], bytes);
    drop(held);
    assert_eq!(world.retained_memory_bytes()["guide_costs"], 0);
}

#[test]
fn office_ground_round_trips_every_step_mask_including_isolated_seeds() {
    let cells: Vec<_> = (0..=u8::MAX)
        .map(Some)
        .chain([None, Some(0), None])
        .collect();
    let mut masks = Masks::pack(cells.clone());
    assert!((0..cells.len()).map(|slot| masks.get(slot)).eq(cells));
    assert_eq!(masks.storage_bytes(), 259 + 5 * size_of::<u64>());
    let before = masks.clone();
    for (slot, cell) in [
        (0, None),
        (64, Some(0)),
        (256, Some(0)),
        (257, Some(1)),
        (258, Some(255)),
    ] {
        masks.set(slot, cell);
        assert_eq!(masks.get(slot), cell);
    }
    assert!(masks.changes(&before).eq([0, 64, 256, 257, 258]));
    assert!(before.changes(&before).next().is_none());
}

#[test]
fn the_unobstructed_uniform_guide_needs_no_cost_grid() {
    let world = GameWorld::new(WorldConfig::new(192, 192, Seed(7)).unwrap()).unwrap();
    let bounds = TileRect::from_xywh(0, 0, 160, 160);
    let origin = TileRect::from_xywh(64, 64, 32, 32);
    let field = Field::new(&world, TerrainKey::new(&world, PlayerId(0), origin, bounds)).unwrap();
    let guide = world.route_guide(PlayerId(0), origin, bounds).unwrap();
    assert_eq!(field.grid_bytes(), 0);
    assert_eq!(world.retained_memory_bytes()["guide_costs"], 0);
    for tile in tiles(bounds) {
        assert_eq!(guide.cost(tile), field.cost(tile));
    }
}
