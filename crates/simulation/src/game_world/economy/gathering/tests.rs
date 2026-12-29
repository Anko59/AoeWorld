use super::*;
use aoe_core::{Seed, TileRect, WorldConfig, WorldPosition};
use aoe_map::ResourceNode;

use crate::game_world::tests::economy::fixture;

mod conservation;
mod facing;
mod gold;
mod occupancy;
mod repeated_orders;
mod replacement;
mod return_routes;
mod traffic;
mod unloading;
fn resource_mainland() -> (GameWorld, ResourceNode) {
    let (package, pages, water) = fixture::flat_fixture(false);
    let mut world =
        GameWorld::from_prepared_map(package, pages, water, Vec::new(), Vec::new()).unwrap();
    let Terrain::Map { generator, overlay } = &mut world.terrain else {
        unreachable!()
    };
    let mut nodes = Vec::new();
    for y in 0..8 {
        for x in 0..8 {
            nodes.extend(generator.chunk(x, y).unwrap().resources);
        }
    }
    let node = *nodes
        .iter()
        .find(|node| {
            node.kind == ResourceKind::Wood
                && (32..224).contains(&node.tile.x)
                && (32..224).contains(&node.tile.y)
        })
        .unwrap();
    for other in nodes {
        if other.id != node.id {
            overlay
                .deplete(generator, other.id, other.initial_amount)
                .unwrap();
        }
    }
    (world, node)
}

fn fresh_task() -> GatherTask {
    let (mut world, node) = resource_mainland();
    let start = TileCoord::new(node.tile.x - 1, node.tile.y);
    let villager = world
        .spawn_villager(PlayerId(0), position(start).unwrap())
        .unwrap();
    world.issue_gather(PlayerId(0), villager, node.id).unwrap();
    world.economy.gatherers.remove(&villager).unwrap()
}

fn return_world(start: TileCoord, isolated: TileCoord) -> (GameWorld, EntityId) {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    world
        .place_town_center(PlayerId(0), TileCoord::new(128, 128))
        .unwrap();
    for dy in -1..=1 {
        for dx in -1..=1 {
            if dx != 0 || dy != 0 {
                world
                    .economy
                    .blocked_tiles
                    .insert(TileCoord::new(isolated.x + dx, isolated.y + dy));
            }
        }
    }
    let villager = world
        .spawn_villager(PlayerId(0), position(start).unwrap())
        .unwrap();
    let index = world.lookup[&villager];
    world.units[index].state.carried = Some(CarriedResource {
        kind: ResourceKind::Wood,
        amount: 10,
    });
    let mut task = fresh_task();
    world.begin_return(villager, &mut task);
    // The closest perimeter tile is sealed off: the planner's sealed-
    // destination proof refuses it when the order is issued (it used to be a
    // search of the whole map), so the trip takes the next tile at once.
    assert_ne!(
        world.movement_order(villager).unwrap().target_tile,
        isolated
    );
    world.economy.gatherers.insert(villager, task);
    (world, villager)
}

#[test]
fn exhausted_return_choices_stop_searching_and_keep_the_load() {
    let (mut world, villager) = return_world(TileCoord::new(88, 129), TileCoord::new(127, 129));
    for y in 126..=133 {
        for x in 126..=133 {
            if x == 126 || x == 133 || y == 126 || y == 133 {
                world
                    .insert_building(
                        PlayerId(1),
                        crate::BuildingKind::PalisadeWall,
                        TileRect::from_xywh(x, y, 1, 1),
                        true,
                    )
                    .unwrap();
            }
        }
    }
    for _ in 0..4000 {
        world.advance();
        if world.gather_target(villager).is_none() {
            assert!(
                world
                    .unit(villager)
                    .unwrap()
                    .carried
                    .is_some_and(|load| load.amount == 10)
            );
            assert!(world.movement_order(villager).is_none());
            let usage = world.navigation_cache.usage();
            for _ in 0..100 {
                world.advance();
            }
            assert_eq!(
                world.navigation_cache.usage(),
                usage,
                "terminal job must not restart searches"
            );
            return;
        }
    }
    panic!("all failed drop-off choices must leave a bounded terminal job");
}

#[test]
fn walking_resource_reach_follows_closed_and_reopened_ground() {
    let mut w = GameWorld::new(WorldConfig::new(128, 128, Seed(1)).unwrap()).unwrap();
    let player = PlayerId(0);
    let worker = w
        .spawn_villager(player, position(TileCoord::new(35, 40)).unwrap())
        .unwrap();
    let resource = TileCoord::new(40, 40);
    assert!(w.walking_resource_reachable(worker, resource));
    let mut walls = Vec::new();
    for dy in -2..=2_i32 {
        for dx in -2..=2_i32 {
            if dx.abs() == 2 || dy.abs() == 2 {
                walls.push(
                    w.insert_building(
                        player,
                        crate::BuildingKind::PalisadeWall,
                        TileRect::from_xywh(resource.x + dx, resource.y + dy, 1, 1),
                        true,
                    )
                    .unwrap(),
                );
            }
        }
    }
    assert!(!w.walking_resource_reachable(worker, resource));
    for wall in walls {
        w.remove_building(wall);
    }
    assert!(w.walking_resource_reachable(worker, resource));
}

#[test]
fn office_contact_matches_a_walked_approach_when_the_view_leaves() {
    let tree = TileCoord::new(13, 10);
    let contact = TileCoord::new(12, 10);
    let spot = WorldPosition::from_tile_center(contact).unwrap();
    let mut task = GatherTask::new(1, tree, ResourceKind::Wood, None);
    task.phase = GatherPhase::Gathering;
    task.work_position = Some(spot);
    assert_eq!(task.office_contact(), contact);

    task.work_position = WorldPosition::from_tile_center(TileCoord::new(10, 10)).ok();
    task.office_spot = Some((spot, 500));
    assert_eq!(task.office_contact(), contact);
}
