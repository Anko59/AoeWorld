use super::*;
use crate::Terrain;
use crate::game_world::terrain_fixtures::build;

#[test]
fn harvesting_a_walking_zone_keeps_the_field_and_the_patch_assignment() {
    let mut world = build("general-forest").world;
    let player = PlayerId(0);
    let sources = vec![
        (EntityId(1), TileRect::from_xywh(61, 27, 4, 4)),
        (EntityId(2), TileRect::from_xywh(97, 27, 4, 4)),
    ];
    let Terrain::Map { overlay, .. } = &world.terrain else {
        unreachable!()
    };
    let harvested = overlay
        .starting_nodes()
        .find(|node| node.tile == TileCoord::new(81, 29))
        .unwrap();
    let remaining = TileCoord::new(82, 29);
    let before = install(&mut world, player, &sources);
    assert_eq!(
        before.patch_owner(harvested.tile),
        before.patch_owner(remaining)
    );
    let owner = before.patch_owner(remaining).expect("forest has a Steward");
    world
        .prepare_resource_depletion(harvested.id, harvested.initial_amount)
        .unwrap()
        .commit();
    assert!(
        refresh(&mut world, player).is_none(),
        "a harvest rebuilt the zone"
    );
    assert_eq!(before.patch_owner(remaining), Some(owner));
}

#[test]
fn a_walking_zone_respects_walls_and_its_owners_gate() {
    use crate::BuildingKind;
    use aoe_core::{Seed, WorldConfig};

    let mut world = GameWorld::new(WorldConfig::new(32, 32, Seed(1)).unwrap()).unwrap();
    let player = PlayerId(0);
    let sources = vec![(EntityId(1000), TileRect::from_xywh(7, 12, 4, 4))];
    let far = TileCoord::new(20, 16);
    crate::game_world::tests::economy::fixture::survey(&mut world, player, far, 30);
    let before = install(&mut world, player, &sources);
    assert!(before.owns(sources[0].0, far));

    for y in (0..32).filter(|y| !(12..16).contains(y)) {
        world
            .insert_building(
                player,
                BuildingKind::StoneWall,
                TileRect::from_xywh(15, y, 1, 1),
                true,
            )
            .unwrap();
    }
    let gate = world
        .insert_building(
            player,
            BuildingKind::StoneGate,
            TileRect::from_xywh(15, 12, 1, 4),
            true,
        )
        .unwrap();
    let through_gate = refresh(&mut world, player).unwrap();
    assert!(through_gate.owns(sources[0].0, far));
    let open_shape = published_shape(&world, player, sources[0].0);
    world.set_gate_locked(player, gate, true).unwrap();
    let locked = refresh(&mut world, player).unwrap();
    assert!(!locked.owns(EntityId(1000), far));
    assert_ne!(published_shape(&world, player, sources[0].0), open_shape);
}

#[test]
fn a_walking_zone_grows_only_over_explored_ground() {
    use aoe_core::{Seed, WorldConfig};

    let mut world = GameWorld::new(WorldConfig::new(96, 32, Seed(1)).unwrap()).unwrap();
    let player = PlayerId(0);
    let office = EntityId(1000);
    let sources = vec![(office, TileRect::from_xywh(7, 12, 4, 4))];
    let (near, far) = (TileCoord::new(14, 14), TileCoord::new(40, 14));
    crate::game_world::tests::economy::fixture::survey(
        &mut world,
        player,
        TileCoord::new(9, 14),
        8,
    );
    let before = install(&mut world, player, &sources);
    assert!(before.owns(office, near));
    assert!(
        !before.owns(office, far),
        "the zone crossed unexplored ground"
    );
    crate::game_world::tests::economy::fixture::survey(
        &mut world,
        player,
        TileCoord::new(26, 14),
        20,
    );
    let after = refresh(&mut world, player).expect("new ground rebuilds the zone");
    assert!(after.owns(office, far));
}

#[test]
fn an_unwatched_players_zone_looks_a_quarter_as_often() {
    use aoe_core::{Seed, WorldConfig};

    let mut world = GameWorld::new(WorldConfig::new(32, 32, Seed(1)).unwrap()).unwrap();
    let player = PlayerId(0);
    install(
        &mut world,
        player,
        &[(EntityId(1000), TileRect::from_xywh(7, 12, 4, 4))],
    );
    let hz = world.config.tick_hz;
    let looks = |world: &mut GameWorld, watched: bool| {
        (u64::from(hz)..u64::from(hz) * 65)
            .filter(|&tick| {
                let due = world
                    .economy
                    .walking
                    .stewards
                    .due(tick, hz, false, |_| watched);
                !due.is_empty()
            })
            .count()
    };
    assert_eq!(looks(&mut world, true), 8);
    assert_eq!(looks(&mut world, false), 2);
}

fn install(
    world: &mut GameWorld,
    player: PlayerId,
    sources: &[(EntityId, TileRect)],
) -> Arc<Walking> {
    for &(id, rect) in sources {
        world.economy.walking.stewards.set(player, id, Some(rect));
    }
    refresh(world, player).unwrap()
}

fn refresh(world: &mut GameWorld, player: PlayerId) -> Option<Arc<Walking>> {
    let key = Groups::key(player);
    let cache = &world.economy.walking;
    let next = cache.stewards.refresh(world, key, false)?;
    world
        .economy
        .walking
        .stewards
        .publish(key, next.clone(), true);
    Some(next)
}

#[test]
fn an_enemy_gate_keeps_a_walking_zone_out_open_or_closed() {
    use crate::BuildingKind;
    use aoe_core::{Seed, WorldConfig};

    let mut world = GameWorld::new(WorldConfig::new(32, 32, Seed(1)).unwrap()).unwrap();
    for y in (0..32).filter(|y| !(12..16).contains(y)) {
        world
            .insert_building(
                PlayerId(0),
                BuildingKind::StoneWall,
                TileRect::from_xywh(15, y, 1, 1),
                true,
            )
            .unwrap();
    }
    let gate = world
        .insert_building(
            PlayerId(0),
            BuildingKind::StoneGate,
            TileRect::from_xywh(15, 12, 1, 4),
            true,
        )
        .unwrap();
    let player = PlayerId(1);
    let office = EntityId(1000);
    let far = TileCoord::new(20, 16);
    let closed = install(
        &mut world,
        player,
        &[(office, TileRect::from_xywh(7, 12, 4, 4))],
    );
    assert!(!closed.owns(office, far));

    // The gate opens only while its owner's units pass (#978: following it
    // rebuilt every other player's zones around it on each toggle).
    world.restore_gate(gate, true);
    assert!(refresh(&mut world, player).is_none_or(|open| {
        !open.owns(office, far)
            && Arc::ptr_eq(&closed.fields[0].active.field, &open.fields[0].active.field)
    }));
}

#[test]
fn a_repaired_walking_field_matches_a_fresh_one_as_walls_rise_and_fall() {
    use crate::BuildingKind;

    let mut world = build("river").world;
    let player = PlayerId(0);
    let origin = TileRect::from_xywh(20, 35, 4, 4);
    let first = install(&mut world, player, &[(EntityId(1), origin)]);
    let fresh = |world: &GameWorld| {
        let bounds = Field::bounds(world, origin);
        Field::new(world, field::TerrainKey::new(world, player, origin, bounds)).unwrap()
    };
    let same = |a: &Field, b: &Field| {
        let bounds = b.terrain.bounds;
        assert_eq!(a.terrain.bounds, bounds);
        let differing = field::tiles(bounds)
            .filter(|&tile| a.cost(tile) != b.cost(tile))
            .count();
        assert_eq!(differing, 0, "tiles whose walk cost differs");
    };
    let walls: Vec<_> = (28..48)
        .filter_map(|y| {
            world
                .insert_building(
                    player,
                    BuildingKind::StoneWall,
                    TileRect::from_xywh(30, y, 1, 1),
                    true,
                )
                .ok()
        })
        .collect();
    assert!(walls.len() > 10, "the fixture has land for the wall");
    let walled = refresh(&mut world, player).unwrap();
    assert!(!Arc::ptr_eq(
        &first.fields[0].active.field,
        &walled.fields[0].active.field
    ));
    same(&walled.fields[0].active.field, &fresh(&world));

    // Half the wall falls: a state no earlier field was built for.
    for &id in walls.iter().step_by(2) {
        world.remove_building(id);
    }
    let breached = refresh(&mut world, player).unwrap();
    assert!(!Arc::ptr_eq(
        &first.fields[0].active.field,
        &breached.fields[0].active.field
    ));
    same(&breached.fields[0].active.field, &fresh(&world));
}

#[test]
fn an_office_keeps_one_field_after_its_walls_change() {
    use crate::BuildingKind;

    let mut world = build("river").world;
    let player = PlayerId(0);
    let origin = TileRect::from_xywh(20, 35, 4, 4);
    let first = install(&mut world, player, &[(EntityId(1), origin)]);
    let before = Arc::downgrade(&first.fields[0].active.field);
    let one_field = first.fields[0].active.field.grid_bytes();
    assert!(one_field > 0);
    drop(first);
    let wall = world
        .insert_building(
            player,
            BuildingKind::StoneWall,
            TileRect::from_xywh(30, 36, 1, 1),
            true,
        )
        .unwrap();
    let walled = refresh(&mut world, player).unwrap();
    assert!(before.upgrade().is_none(), "the replaced field is released");
    let after = Arc::downgrade(&walled.fields[0].active.field);
    drop(walled);
    world.remove_building(wall);
    let open = refresh(&mut world, player).unwrap();
    assert!(
        after.upgrade().is_none(),
        "no alternate keeps the old grids"
    );
    assert_eq!(open.fields[0].active.field.grid_bytes(), one_field);
}

#[test]
fn a_box_scan_of_ownership_matches_asking_tile_by_tile() {
    let mut world = build("general-forest").world;
    let player = PlayerId(0);
    let sources = [
        (EntityId(1), TileRect::from_xywh(61, 27, 4, 4)),
        (EntityId(2), TileRect::from_xywh(97, 27, 4, 4)),
        (EntityId(3), TileRect::from_xywh(80, 60, 4, 4)),
    ];
    let walking = install(&mut world, player, &sources);
    let mut contested = 0;
    for (index, &(id, _)) in sources.iter().enumerate() {
        let bounds = walking.fields[index].active.field.terrain.bounds;
        let scanned = walking.owned(index);
        for (tile, mine) in field::tiles(bounds).zip(scanned) {
            assert_eq!(mine, walking.owns(id, tile), "office {id:?} at {tile:?}");
            contested += usize::from(!mine && walking.owner(tile).is_some());
        }
    }
    assert!(contested > 0, "fixture: the boxes overlap");
}

#[test]
fn raw_ownership_keeps_ties_at_clipped_edges_with_mixed_fields() {
    use crate::BuildingKind;
    use aoe_core::{Seed, WorldConfig};

    let player = PlayerId(0);
    let mut world = GameWorld::new(WorldConfig::new(384, 160, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    world
        .insert_building(
            player,
            BuildingKind::StoneWall,
            TileRect::from_xywh(240, 80, 1, 1),
            true,
        )
        .unwrap();
    let sources = [
        (EntityId(10), TileRect::from_xywh(181, 78, 4, 4)),
        (EntityId(20), TileRect::from_xywh(15, 78, 4, 4)),
        (EntityId(30), TileRect::from_xywh(365, 131, 4, 4)),
    ];
    let walking = install(&mut world, player, &sources);
    assert!(walking.fields[0].active.field.grid_bytes() > 0);
    assert_eq!(walking.fields[1].active.field.grid_bytes(), 0);
    assert_eq!(
        walking.raw_owner(TileCoord::new(100, 80)),
        Some(EntityId(10))
    );
    for (index, &(id, _)) in sources.iter().enumerate() {
        let bounds = walking.fields[index].active.field.terrain.bounds;
        let scanned = walking.owned(index);
        assert_eq!(scanned.len(), (bounds.width() * bounds.height()) as usize);
        for (tile, mine) in field::tiles(bounds).zip(scanned) {
            assert_eq!(mine, walking.raw_owner(tile) == Some(id), "{id:?} {tile:?}");
        }
    }
}

#[test]
fn a_field_over_bounds_that_cut_through_its_office_does_not_index_past_them() {
    let world = build("river").world;
    let player = PlayerId(0);
    let origin = TileRect::from_xywh(20, 35, 4, 4);
    // A route guide's box need not hold its whole office: this one stops short of its last row.
    let bounds = TileRect::new(TileCoord::new(10, 30), TileCoord::new(22, 37));
    let field = Field::new(
        &world,
        field::TerrainKey::new(&world, player, origin, bounds),
    )
    .unwrap();
    assert!(field.cost(TileCoord::new(21, 36)).is_some());
    assert_eq!(field.cost(TileCoord::new(21, 37)), None);
}

fn published_shape(
    world: &GameWorld,
    player: PlayerId,
    office: EntityId,
) -> Arc<[crate::OfficeZoneChunk]> {
    world
        .office_zones(player, false)
        .find(|(id, _)| *id == office)
        .unwrap()
        .1
}

#[test]
fn an_enclosed_forest_clearing_is_in_the_published_shape_up_to_sixteen_tiles() {
    use crate::game_world::terrain_fixtures::trees;

    let mut world = build("general-forest").world;
    let player = PlayerId(0);
    let office = EntityId(1000);
    // Trees carry their entire resource patch past the 100-tile walking
    // radius. The small clearing there straddles two shape chunks.
    for (x, y, side, gap) in [(29, 136, 4, false), (42, 136, 5, false), (57, 136, 4, true)] {
        let w = side + 2;
        trees(&mut world, TileRect::from_xywh(x, 126, 1, y - 126));
        trees(&mut world, TileRect::from_xywh(x, y, w, 1));
        trees(&mut world, TileRect::from_xywh(x, y + w - 1, w, 1));
        trees(&mut world, TileRect::from_xywh(x, y + 1, 1, side));
        trees(
            &mut world,
            TileRect::from_xywh(x + w - 1, y + 1, 1, side - i32::from(gap)),
        );
    }
    let origin = TileRect::from_xywh(43, 30, 4, 4);
    let walking = install(&mut world, player, &[(office, origin)]);
    let bitmap = published_shape(&world, player, office);
    let includes = |bitmap: &[crate::OfficeZoneChunk], tile: TileCoord| {
        let (cx, cy) = page(tile, CHUNK_TILES);
        bitmap.iter().any(|(chunk, rows)| {
            *chunk == TileCoord::new(cx, cy)
                && rows[tile.y.rem_euclid(CHUNK_TILES) as usize]
                    & (1 << tile.x.rem_euclid(CHUNK_TILES))
                    != 0
        })
    };
    for tile in field::tiles(TileRect::from_xywh(30, 137, 4, 4)) {
        assert!(
            !walking.owns(office, tile),
            "the clearing is past the walking radius"
        );
        assert!(
            includes(&bitmap, tile),
            "missing small enclosed clearing tile {tile:?}"
        );
    }
    assert!(
        !includes(&bitmap, TileCoord::new(44, 138)),
        "keep holes larger than sixteen tiles"
    );
    assert!(
        !includes(&bitmap, TileCoord::new(59, 138)),
        "an opening stays part of the unowned exterior"
    );

    let key = Groups::key(player);
    world
        .economy
        .walking
        .vassals
        .set(player, office, Some(origin));
    let vassals = world
        .economy
        .walking
        .vassals
        .refresh(&world, key, true)
        .unwrap();
    world
        .economy
        .walking
        .vassals
        .publish(key, vassals.clone(), false);
    let (_, bitmap) = world.office_zones(player, true).next().unwrap();
    for tile in field::tiles(TileRect::from_xywh(30, 137, 4, 4)) {
        assert_eq!(
            world.economy.walking.vassals.owner(player, tile),
            Some(office)
        );
        assert!(vassals.owns(office, tile));
        assert!(includes(&bitmap, tile));
    }
    for tile in [TileCoord::new(44, 138), TileCoord::new(59, 138)] {
        assert_eq!(world.economy.walking.vassals.owner(player, tile), None);
        assert!(!includes(&bitmap, tile));
    }
    assert!(world.vassal_forest_clearing_tiles() >= 16);
}

#[test]
fn a_rivals_tile_is_excluded_from_an_enclosed_clearing() {
    let point = TileCoord::new(1, 1);
    let mut rows = [0; 32];
    rows[..3].copy_from_slice(&[0b111, 0b101, 0b111]);
    let mut chunks = BTreeMap::from([(TileCoord::new(0, 0), rows)]);
    holes::fill(&mut chunks, |tile| tile != point, |_| {});
    assert_eq!(chunks[&TileCoord::new(0, 0)][1], 0b101);
}

#[test]
fn vassal_clearings_reject_a_component_that_another_office_owns() {
    let office = EntityId(3);
    let rival = EntityId(5);
    let west = TileCoord::new(30, 137);
    let east = TileCoord::new(31, 137);
    let clearing = [west, east];
    let candidates = || std::iter::once((office, clearing.as_slice()));
    assert!(holes::claim(candidates(), |tile| (tile == east).then_some(rival)).is_empty());
    let claimed = holes::claim(candidates(), |tile| (tile == east).then_some(office));
    assert_eq!(claimed, BTreeMap::from([(west, office)]));
}

mod plain_map;
mod shape;
