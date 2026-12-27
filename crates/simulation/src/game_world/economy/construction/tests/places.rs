//! Builders stand round a site as closely as their bodies fit, corners included, and never on
//! each other.
use super::*;

const PLAYER: PlayerId = PlayerId(0);

/// A site of `side` tiles at (30, 30) and `count` villagers sent to it from the west.
fn crew(kind: BuildingKind, side: i32, count: i32) -> (GameWorld, EntityId, Vec<EntityId>) {
    let mut world = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let rect = TileRect::from_xywh(30, 30, side, side);
    let site = world.insert_building(PLAYER, kind, rect, false).unwrap();
    let men: Vec<_> = (0..count)
        .map(|i| {
            let at = position(TileCoord::new(26 - i / 5, 29 + i % 5)).unwrap();
            world.spawn_villager(PLAYER, at).unwrap()
        })
        .collect();
    assert!(world.assign_builders(&men, |_| site));
    (world, site, men)
}

fn at_work(world: &GameWorld, men: &[EntityId]) -> Vec<crate::GameUnit> {
    men.iter()
        .filter_map(|&id| world.unit(id))
        .filter(|u| u.task == UnitTask::Building)
        .collect()
}

fn gap(at: aoe_core::WorldPosition, rect: TileRect) -> i64 {
    crate::game_world::movement_step::slots::footprint_distance_squared(at, rect).isqrt()
}

#[test]
fn twenty_builders_share_one_house_without_standing_on_each_other() {
    let (mut world, site, men) = crew(BuildingKind::House, 2, 20);
    // Keep the site unfinished while the whole crew arrives.
    world.economy.buildings.get_mut(&site).unwrap().work_total = 1 << 40;
    for _ in 0..60 * world.config.tick_hz {
        world.advance();
    }
    let rect = world.building(site).unwrap().footprint;
    let working = at_work(&world, &men);
    // The tiles round a house are twelve: its crew no longer stops there.
    assert!(working.len() >= 18, "only {} at work", working.len());
    let body = i64::from(2 * UnitKind::Villager.collision_radius());
    for (i, a) in working.iter().enumerate() {
        assert!(!a.moving && gap(a.position, rect) <= 309, "{a:?}");
        for b in &working[i + 1..] {
            let (x, y) = (a.position.x - b.position.x, a.position.y - b.position.y);
            let apart = (i64::from(x) * i64::from(x) + i64::from(y) * i64::from(y)).isqrt();
            assert!(
                apart >= body - 1,
                "{apart} between {:?} and {:?}",
                a.id,
                b.id
            );
        }
    }
    let mut tiles: Vec<_> = working.iter().map(|u| u.position.tile_floor()).collect();
    tiles.sort_unstable();
    tiles.dedup();
    assert!(tiles.len() < working.len(), "some share a tile");
}

#[test]
fn a_builder_walks_up_to_a_corner_before_it_works() {
    let mut world = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let rect = TileRect::from_xywh(30, 30, 2, 2);
    let site = world
        .insert_building(PLAYER, BuildingKind::House, rect, false)
        .unwrap();
    // The far end of the tile that touches the house only with its corner.
    let far = aoe_core::WorldPosition::new(29 * 1024 + 210, 29 * 1024 + 210);
    let man = world.spawn_villager(PLAYER, far).unwrap();
    assert!(world.assign_builders(&[man], |_| site));
    for _ in 0..20 * world.config.tick_hz {
        world.advance();
        let unit = world.unit(man).unwrap();
        if unit.task == UnitTask::Building {
            assert!(gap(unit.position, rect) <= 309, "{:?}", unit.position);
            return;
        }
    }
    panic!("never at work: {:?}", world.unit(man));
}

#[test]
fn a_builder_whose_place_is_taken_works_beside_it_on_the_same_side() {
    let (mut world, site, men) = crew(BuildingKind::House, 2, 1);
    let goal = world.movement_order(men[0]).unwrap().destination;
    let other = world.spawn_villager(PLAYER, goal).unwrap();
    for _ in 0..20 * world.config.tick_hz {
        world.advance();
        if !at_work(&world, &men).is_empty() {
            break;
        }
    }
    assert_eq!(at_work(&world, &men).len(), 1, "gave the site up");
    assert!(world.unit(other).is_some() && world.building(site).is_some());
}

/// The table of the pull request: how long 5, 10 and 20 builders need.
#[test]
fn build_times_of_five_ten_and_twenty_builders() {
    for (kind, name, side) in [
        (BuildingKind::House, "House", 2),
        (BuildingKind::Castle, "Castle", 4),
        (BuildingKind::Wonder, "Palace", 5),
    ] {
        let mut last = f64::MAX;
        for count in [5, 10, 20] {
            let (mut world, site, men) = crew(kind, side, count);
            let hz = world.config.tick_hz;
            let (mut ticks, mut most, mut rate) = (0, 0, 0);
            let mut left = world.economy.buildings[&site].work_total;
            // A slow building shows its crew's pace within a minute.
            while left > 0 && ticks < 60 * hz {
                world.advance();
                ticks += 1;
                most = most.max(at_work(&world, &men).len());
                // A settled crew's work is counted when it is asked for.
                let b = world.building(site).unwrap();
                let now = b.work_total - b.work_done;
                (rate, left) = (left - now, now);
            }
            assert!(left == 0 || rate > 0, "{name}: nobody at work");
            let rest = if left == 0 { 0 } else { left / rate };
            let seconds = (u64::from(ticks) + rest) as f64 / f64::from(hz);
            eprintln!("BUILD {name} {count} sent, {most} at work: {seconds:.0} s");
            assert!(seconds < last, "{name}: {count} are no faster");
            last = seconds;
        }
    }
}

#[test]
fn a_lone_builder_facing_a_free_wall_walks_straight_to_it() {
    let mut world = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let rect = TileRect::from_xywh(30, 30, 2, 2);
    let site = world
        .insert_building(PLAYER, BuildingKind::House, rect, false)
        .unwrap();
    let at = position(TileCoord::new(26, 30)).unwrap();
    let worker = world.spawn_villager(PLAYER, at).unwrap();
    assert!(world.assign_builders(&[worker], |_| site));
    let goal = world.movement_order(worker).unwrap().destination;
    assert_eq!(goal.y, at.y);
    assert!(gap(goal, world.building(site).unwrap().footprint) <= 309);
}

#[test]
fn a_new_wall_invalidates_a_waypoint_in_the_open_tile_beside_it() {
    let mut world = GameWorld::new(WorldConfig::new(96, 96, Seed(7)).unwrap()).unwrap();
    let from = position(TileCoord::new(30, 32)).unwrap();
    let worker = world.spawn_villager(PLAYER, from).unwrap();
    let goal = position(TileCoord::new(26, 34)).unwrap();
    world.issue_move(worker, goal).unwrap();
    let index = world.lookup[&worker];
    let mut order = world.units[index].order.unwrap();
    // Scale seed 5: a refined waypoint exactly on the south edge of a
    // house. The centre is outside the site but the body cannot fit.
    order.origin = from;
    order.waypoint = aoe_core::WorldPosition::new(from.x, 32 * 1024);
    order.segment_length = crate::game_path::segment_length(0, -512);
    order.travelled = 0;
    world.clear_planner(index);
    world.units[index].route.clear();
    world.units[index].state.moving = true;
    world.units[index].state.planning = false;
    world.units[index].order = Some(order);
    let rect = TileRect::from_xywh(30, 30, 2, 2);
    world
        .insert_building(PLAYER, BuildingKind::House, rect, true)
        .unwrap();
    for _ in 0..400 {
        world.advance();
        assert!(world.movement_obstruction_ticks(worker).unwrap_or(0) <= 128);
    }
    assert_eq!(
        world.unit(worker).unwrap().position.tile_floor(),
        goal.tile_floor()
    );
}
