//! Unseen towns and woods their villagers cannot walk into (#2434).
use super::*;
use aoe_core::TileRect;

/// A town short of wood on bare ground, its `villagers` idle beside it, and a
/// solid wood on each of `woods`.
fn town(woods: &[TileRect], villagers: usize) -> (GameWorld, Vec<EntityId>) {
    let (package, pages, water) = fixture::flat_fixture(false);
    let generator = package
        .generator_with_environment(pages.clone(), water.clone(), Vec::new(), Vec::new())
        .unwrap();
    let mut w =
        GameWorld::from_prepared_map(package, pages, water, Vec::new(), Vec::new()).unwrap();
    let seat = PlayerId(0);
    for (x, y) in (0..8).flat_map(|x| (0..8).map(move |y| (x, y))) {
        for node in generator.chunk(x, y).unwrap().resources {
            w.deplete_resource(node.id, node.initial_amount).unwrap();
        }
    }
    if let Terrain::Map { generator, overlay } = &mut w.terrain {
        for tile in woods.iter().flat_map(|wood| tiles(*wood)) {
            if generator.object_at(tile).is_none()
                && generator.tile_at(tile).is_some_and(|p| p.passable)
            {
                let tree = aoe_map::ResourceNode::starting(tile, ResourceKind::Wood).unwrap();
                overlay.insert_starting_resource(generator, tree).unwrap();
            }
        }
    }
    w.resource_chunks.get_mut().unwrap().clear();
    w.resource_collision_changed();
    let center = TileRect::from_xywh(122, 126, 4, 4);
    let center = w
        .insert_building(seat, BuildingKind::TownCenter, center, true)
        .unwrap();
    let owner = w.economy.players.get_mut(&seat).unwrap();
    owner.age = Age::Castle;
    owner.stockpile = Stockpile {
        food: 10_000,
        wood: 0,
        stone: 10_000,
        gold: 10_000,
    };
    let at = |tile| WorldPosition::from_tile_center(tile).unwrap();
    // Two tiles apart, so that one of them can be walled in alone.
    let places: Vec<_> = tiles(TileRect::from_xywh(130, 118, 9, 20))
        .filter(|tile| tile.x % 3 == 0 && tile.y % 3 == 0 && w.tile_free(*tile))
        .take(villagers)
        .collect();
    let workers = places
        .into_iter()
        .map(|tile| w.spawn_villager(seat, at(tile)).unwrap())
        .collect();
    let steward = at(TileCoord::new(121, 126));
    let steward = w.spawn_kind(seat, UnitKind::Steward, steward).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    w.set_diplomacy_ai_seats(&[seat]);
    w.issue_garrison(seat, steward, center).unwrap();
    w.advance_garrisons(&mut Vec::new());
    (w, workers)
}

fn tiles(rect: TileRect) -> impl Iterator<Item = TileCoord> {
    (rect.min.y..rect.max.y)
        .flat_map(move |y| (rect.min.x..rect.max.x).map(move |x| TileCoord::new(x, y)))
}

fn cutting(w: &GameWorld, workers: &[EntityId]) -> usize {
    let cuts = |id: &&EntityId| w.gathering_kind(**id) == Some(ResourceKind::Wood);
    workers.iter().filter(cuts).count()
}

/// Every idle villager was sent to each tree the town knew, and refused there.
#[test]
fn an_unseen_town_passes_over_a_wood_without_a_way_for_one_farther_off() {
    let walled = TileRect::from_xywh(152, 116, 16, 16);
    let open = TileRect::from_xywh(184, 116, 16, 16);
    let (mut w, workers) = town(&[walled, open], 12);
    let ring = TileRect::from_xywh(151, 115, 18, 18);
    for tile in tiles(ring).filter(|&tile| !walled.contains(tile)) {
        let wall = TileRect::from_xywh(tile.x, tile.y, 1, 1);
        w.insert_building(PlayerId(0), BuildingKind::StoneWall, wall, true)
            .unwrap();
    }
    let ticks = 60 * w.config().tick_hz;
    advance(&mut w, ticks);
    let counters = w.counters();
    assert!(counters["closed_trees"] > 0, "the walled wood was not seen");
    assert_eq!(counters["steward_gather_unreachable"], 0);
    let cutting = cutting(&w, &workers);
    assert!(cutting >= 10, "{cutting} of 12 cut wood");
}

/// He came first, was refused at every tree, and nobody else was asked.
#[test]
fn a_villager_shut_in_does_not_keep_the_others_from_the_wood() {
    let wood = TileRect::from_xywh(160, 116, 16, 16);
    let (mut w, workers) = town(&[wood], 12);
    building::shut_in(&mut w, workers[0]);
    let ticks = 60 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert_eq!(w.counters()["steward_gather_unreachable"], 0);
    let cutting = cutting(&w, &workers[1..]);
    assert!(cutting >= 9, "{cutting} of 11 cut wood");
}
