//! PR 9: narrow-water traffic and fishing work, including a temporarily
//! blocked job. Terrain stays hard; compressed one-tile traffic never tunnels.
use super::*;
use aoe_map::ObjectKind;

/// Four fishing ships, two each side of one fish, in a channel `width` tiles
/// wide beside it. Returns (orders refused, ships with a catch, idle ships).
fn fish_river_fixture(width: i32) -> (GameWorld, aoe_map::ResourceNode, i32) {
    let mut w = coast();
    w.set_fog_disabled(true);
    let crate::Terrain::Map { generator, .. } = w.terrain() else {
        panic!("the prepared coast has a map terrain")
    };
    let nodes = (0..5)
        .flat_map(|cy| (0..8).flat_map(move |cx| generator.chunk(cx, cy).unwrap().resources))
        .collect::<Vec<_>>();
    let water = |w: &GameWorld, x: i32, y: i32| {
        w.unit_tile_passable(UnitKind::FishingShip, TileCoord::new(x, y), &|| false)
            .unwrap()
    };
    // A fish with open water along the three rows below it, eight tiles each way.
    let fish = nodes
        .iter()
        .find(|n| {
            n.object == ObjectKind::DeepFish
                && n.tile.y > 8
                && (-8..=8).all(|dx| (1..=3).all(|dy| water(&w, n.tile.x + dx, n.tile.y + dy)))
        })
        .expect("a fish beside a straight reach of water");
    let river = fish.tile.y + 1;
    for x in fish.tile.x - 40..fish.tile.x + 40 {
        for y in river - 6..river + 6 {
            if !(river..river + width).contains(&y) && TileCoord::new(x, y) != fish.tile {
                w.economy.blocked_tiles.insert(TileCoord::new(x, y));
            }
        }
    }
    (w, *fish, river)
}

#[test]
fn a_blocked_fishing_ship_keeps_its_job_until_the_channel_clears() {
    let (mut w, fish, river) = fish_river_fixture(1);
    let id = ship(
        &mut w,
        UnitKind::FishingShip,
        TileCoord::new(fish.tile.x - 6, river),
        0,
    );
    w.issue_gather(PlayerId(0), id, fish.id).unwrap();
    let blocker = ship(
        &mut w,
        UnitKind::Galley,
        TileCoord::new(fish.tile.x - 3, river),
        1,
    );
    w.issue_stance(PlayerId(1), &[blocker], aoe_core::CombatStance::NoAttack)
        .unwrap();
    advance(&mut w, 320);
    assert_eq!(w.gather_target(id), Some(fish.id));
    assert_ne!(w.unit(id).unwrap().task, UnitTask::Idle);
    w.remove_unit(blocker);
    advance(&mut w, 600);
    assert!(w.unit(id).unwrap().carried.is_some());
}

/// A fishing ship sits at the west end of a one-tile river with its approach
/// to the fish refused as unreachable: a static wall closes the river between
/// them, and the refused order is replayed by hand because the wall is built
/// after the ship has been given the job.
fn walled_fishing() -> (GameWorld, EntityId, aoe_map::ResourceNode, Vec<TileCoord>) {
    let (mut w, fish, river) = fish_river_fixture(1);
    let id = ship(
        &mut w,
        UnitKind::FishingShip,
        TileCoord::new(fish.tile.x - 8, river),
        0,
    );
    w.issue_gather(PlayerId(0), id, fish.id).unwrap();
    let wall: Vec<_> = (fish.tile.x - 6..=fish.tile.x + 2)
        .map(|x| TileCoord::new(x, river))
        .collect();
    w.economy.blocked_tiles.extend(wall.iter().copied());
    let index = w.lookup[&id];
    w.units[index].order = None;
    w.units[index].route.clear();
    w.set_movement_error(index, Some(crate::GameWorldError::Unreachable));
    (w, id, fish, wall)
}

#[test]
fn a_permanently_unreachable_fishing_spot_ends_the_job_and_frees_the_fish() {
    let (mut w, id, fish, _wall) = walled_fishing();
    advance(&mut w, 20 * 4);
    assert_eq!(w.gather_target(id), Some(fish.id), "still within the bound");
    advance(&mut w, 20 * 30);
    assert_eq!(w.gather_target(id), None);
    assert_eq!(w.unit(id).unwrap().task, UnitTask::Idle);
    let node = crate::game_world::economy::WorkTarget::Node(fish.id);
    assert_eq!(w.economy.gatherers.count_target(node), 0);
}

#[test]
fn a_fishing_spot_blocked_briefly_resumes_when_it_clears_within_the_bound() {
    let (mut w, id, fish, wall) = walled_fishing();
    advance(&mut w, 20 * 4);
    assert_eq!(w.gather_target(id), Some(fish.id));
    for tile in &wall {
        w.economy.blocked_tiles.remove(tile);
    }
    // As a removed building or opened gate does: routes over it are stale.
    let (first, last) = (wall[0], wall[wall.len() - 1]);
    w.collision_opened(aoe_core::TileRect::new(
        first,
        TileCoord::new(last.x + 1, last.y + 1),
    ));
    advance(&mut w, 20 * 40);
    assert_eq!(w.gather_target(id), Some(fish.id));
    assert!(w.unit(id).unwrap().carried.is_some());
}
