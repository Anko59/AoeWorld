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
mod walking;

#[test]
fn returning_workers_deposit_on_every_side_before_finishing_an_old_target_order() {
    use super::super::BuildingKind;
    let template = fresh_task();
    for kind in [
        BuildingKind::TownCenter,
        BuildingKind::LumberCamp,
        BuildingKind::MiningCamp,
        BuildingKind::Mill,
        BuildingKind::Dock,
    ] {
        let resource = match kind {
            BuildingKind::LumberCamp => ResourceKind::Wood,
            BuildingKind::MiningCamp => ResourceKind::Gold,
            _ => ResourceKind::Food,
        };
        let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
        // The common return/deposit code must use each kind's full footprint.
        let rect = aoe_core::TileRect::from_xywh(128, 128, kind.rules().side, kind.rules().depth);
        let center = world
            .insert_building(PlayerId(0), kind, rect, true)
            .unwrap();
        for tile in perimeter(rect) {
            let worker = world
                .spawn_villager(PlayerId(0), position(tile).unwrap())
                .unwrap();
            let mut task = template.clone();
            task.kind = resource;
            // Even if the old trip targeted the opposite side, touching any
            // perimeter point must deposit immediately, without walking around.
            let target = if tile.y == rect.max.y {
                rect.min.y - 1
            } else {
                rect.max.y
            };
            let target = TileCoord::new(rect.max.x, target);
            world
                .issue_task_move(worker, position(target).unwrap())
                .unwrap();
            task.phase = GatherPhase::Returning;
            task.dropoff = Some(center);
            task.return_target = Some(target);
            let index = world.lookup[&worker];
            world.units[index].state.carried = Some(CarriedResource {
                kind: resource,
                amount: 10,
            });
            let before = world.player_economy(PlayerId(0)).unwrap().stockpile;
            world.economy.gatherers.insert(worker, task);
            world.advance_gathering(&mut |_| true, &mut Vec::new());
            assert!(
                world.unit(worker).unwrap().carried.is_none(),
                "{kind:?} at {tile:?}"
            );
            let mut expected = before;
            expected.deposit(CarriedResource {
                kind: resource,
                amount: 10,
            });
            assert_eq!(
                world.player_economy(PlayerId(0)).unwrap().stockpile,
                expected
            );
            assert!(world.economy.gatherers.get(&worker).is_none_or(|task| {
                task.phase == GatherPhase::Approaching && task.return_target.is_none()
            }));
            assert_ne!(
                world.movement_order(worker).map(|order| order.target_tile),
                Some(target),
                "Deposit must cancel the old return trip before resuming work"
            );
            world.remove_unit(worker);
        }
    }
}

#[test]
fn return_target_is_the_nearest_reachable_point_on_each_buildings_perimeter() {
    use super::super::BuildingKind;
    let template = fresh_task();
    for kind in [
        BuildingKind::TownCenter,
        BuildingKind::LumberCamp,
        BuildingKind::MiningCamp,
        BuildingKind::Mill,
        BuildingKind::Dock,
    ] {
        let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
        let rect = aoe_core::TileRect::from_xywh(128, 128, kind.rules().side, kind.rules().depth);
        let center = world
            .insert_building(PlayerId(0), kind, rect, true)
            .unwrap();
        for start in [
            TileCoord::new(rect.min.x - 8, rect.min.y),
            TileCoord::new(rect.min.x, rect.min.y - 8),
            TileCoord::new(rect.max.x + 8, rect.max.y - 1),
            TileCoord::new(rect.max.x - 1, rect.max.y + 8),
        ] {
            let worker = world
                .spawn_villager(PlayerId(0), position(start).unwrap())
                .unwrap();
            let mut task = template.clone();
            task.kind = match kind {
                BuildingKind::LumberCamp => ResourceKind::Wood,
                BuildingKind::MiningCamp => ResourceKind::Gold,
                _ => ResourceKind::Food,
            };
            // Shore fishermen can use a Dock too.
            task.fish = (kind == BuildingKind::Dock).then_some(aoe_map::ObjectKind::ShoreFish);
            assert!(world.begin_return(worker, &mut task));
            assert_eq!(task.dropoff, Some(center));
            let target = task.return_target.unwrap();
            assert_eq!(
                distance_squared(start, target),
                perimeter(rect)
                    .into_iter()
                    .map(|p| distance_squared(start, p))
                    .min()
                    .unwrap(),
                "{kind:?} from {start:?} chose {target:?}"
            );
            world.remove_unit(worker);
        }
    }
}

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
fn deferred_unreachable_resource_ends_the_gather_job() {
    let (mut world, node) = resource_mainland();
    let Terrain::Map { overlay, .. } = &mut world.terrain else {
        unreachable!()
    };
    // Enclose 59 squared mainland cells around the island: more than one
    // 16,384-work poll, with no search of the unrelated rest of the map.
    // This outer ring plus the island ring uses exactly 256 obstacle tiles.
    for dy in -30..=30_i32 {
        for dx in -30..=30_i32 {
            if dx.abs() == 30 || dy.abs() == 30 {
                let tile = TileCoord::new(node.tile.x + dx, node.tile.y + dy);
                overlay
                    .add_footprint(TileRect::new(tile, TileCoord::new(tile.x + 1, tile.y + 1)))
                    .unwrap();
            }
        }
    }
    for dy in -2..=2_i32 {
        for dx in -2..=2_i32 {
            if dx.abs() == 2 || dy.abs() == 2 {
                let tile = TileCoord::new(node.tile.x + dx, node.tile.y + dy);
                overlay
                    .add_footprint(TileRect::new(tile, TileCoord::new(tile.x + 1, tile.y + 1)))
                    .unwrap();
            }
        }
    }
    let start = TileCoord::new(node.tile.x - 4, node.tile.y);
    let villager = world
        .spawn_villager(PlayerId(0), WorldPosition::from_tile_center(start).unwrap())
        .unwrap();
    // Every tile around the node is sealed off: the sealed-destination proof
    // refuses the job when it is issued, or its search ends soon after.
    if world.issue_gather(PlayerId(0), villager, node.id).is_err() {
        assert!(world.gather_target(villager).is_none());
        assert!(world.movement_order(villager).is_none());
        return;
    }
    for _ in 0..256 {
        world.advance();
        if world.gather_target(villager).is_none() {
            assert_eq!(world.unit(villager).unwrap().task, UnitTask::Idle);
            assert!(world.movement_order(villager).is_none());
            assert_eq!(world.resource_remaining(node.id), Some(node.initial_amount));
            let usage = world.navigation_cache.usage();
            for _ in 0..100 {
                world.advance();
            }
            assert_eq!(world.navigation_cache.usage(), usage);
            return;
        }
    }
    panic!("an unreachable resource must stop instead of restarting its search");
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
fn civilisation_work_rates_distinguish_farms_hunts_herds_and_berries() {
    use crate::civilisation::{CivilisationRules, GatherSource};
    let mut world = GameWorld::new(WorldConfig::new(192, 192, Seed(11)).unwrap()).unwrap();
    let player = PlayerId(0);
    let mut rules = CivilisationRules::new(8);
    rules.set_gather_source_multiplier(GatherSource::Resource(ResourceKind::Food), 11_000);
    rules.set_gather_source_multiplier(GatherSource::Farm, 12_300);
    rules.set_gather_source_multiplier(GatherSource::Hunt, 14_000);
    world.set_civilisation_rules(player, rules).unwrap();
    let at = |x, y| position(TileCoord::new(x, y)).unwrap();
    let villager = world.spawn_villager(player, at(30, 30)).unwrap();
    let deer = world
        .spawn_animal(crate::AnimalKind::Deer, at(32, 30))
        .unwrap();
    let sheep = world
        .spawn_animal(crate::AnimalKind::Sheep, at(34, 30))
        .unwrap();
    let farm = world
        .insert_building(
            player,
            crate::BuildingKind::Farm,
            TileRect::from_xywh(50, 50, 3, 3),
            true,
        )
        .unwrap();
    let index = world.lookup[&villager];
    let mut task = GatherTask::new(1, TileCoord::new(30, 30), ResourceKind::Food, None);
    let (num, den) = world.gather_rate(player, ResourceKind::Food);
    assert_eq!(
        world.gather_tick_rate(index, &task),
        u64::from(num) * 10_000 / u64::from(den)
    );
    task.animal = Some(deer);
    assert_eq!(
        world.gather_tick_rate(index, &task),
        u64::from(crate::AnimalKind::Deer.rules().gather_hundredths) * 14_000
    );
    task.animal = Some(sheep);
    assert_eq!(
        world.gather_tick_rate(index, &task),
        u64::from(crate::AnimalKind::Sheep.rules().gather_hundredths) * 10_000
    );
    task.animal = None;
    task.farm = Some(farm);
    assert_eq!(
        world.gather_tick_rate(index, &task),
        u64::from(crate::game_world::economy::farm::FARMER_WORK_HUNDREDTHS) * 12_300
    );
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

/// Work kept from an emptied tree shortens an unseen trip. In view a cutter
/// with ten pieces of it took one a tick.
#[test]
fn kept_work_is_no_burst_of_wood_when_somebody_looks() {
    let (mut w, node) = resource_mainland();
    let at = TileCoord::new(node.tile.x - 4, node.tile.y);
    let id = w
        .spawn_villager(PlayerId(0), position(at).unwrap())
        .unwrap();
    w.issue_gather(PlayerId(0), id, node.id).unwrap();
    let works = |w: &GameWorld| {
        let task = w.economy.gatherers.get(&id);
        task.is_some_and(|task| task.phase == GatherPhase::Gathering)
    };
    for _ in 0..60 * w.config.tick_hz {
        w.advance();
        if works(&w) {
            break;
        }
    }
    assert!(works(&w), "the villager never began");
    let in_hand = |w: &GameWorld| w.unit(id).unwrap().carried.map_or(0, |load| load.amount);
    let before = in_hand(&w);
    let kept = 8 * u64::from(w.config.tick_hz) * 1_000_000;
    let gatherers = &mut w.economy.gatherers;
    gatherers.update_progress(&id, |task| task.credits = kept);
    for _ in 0..5 * w.config.tick_hz {
        w.advance();
    }
    let cut = in_hand(&w) - before;
    assert!(cut <= 3, "{cut} pieces in five seconds");
}
