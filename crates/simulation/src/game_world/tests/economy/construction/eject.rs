//! Units never stay locked inside a finished building's footprint.
use super::*;

/// Units inside `footprint` or closer to it than movement allows.
fn inside(world: &GameWorld, footprint: TileRect) -> Vec<(EntityId, WorldPosition)> {
    world
        .units()
        .filter(|u| {
            let r = 128;
            let (lo_x, hi_x) = (
                i64::from(footprint.min.x) * 1024,
                i64::from(footprint.max.x) * 1024,
            );
            let (lo_y, hi_y) = (
                i64::from(footprint.min.y) * 1024,
                i64::from(footprint.max.y) * 1024,
            );
            let (x, y) = (i64::from(u.position.x), i64::from(u.position.y));
            let dx = (lo_x - x).max(x - hi_x).max(0);
            let dy = (lo_y - y).max(y - hi_y).max(0);
            dx * dx + dy * dy < r * r
        })
        .map(|u| (u.id, u.position))
        .collect()
}

fn finish(world: &mut GameWorld, id: EntityId) {
    for _ in 0..4000 {
        world.advance();
        if world.building(id).unwrap().is_complete() {
            return;
        }
    }
    panic!("building never completed");
}

#[test]
fn a_house_placed_on_idle_villagers_is_accepted_and_they_step_aside() {
    let (mut world, _, _) = village();
    fixture::survey(&mut world, PlayerId(0), at(100, 100), 8);
    let builder = villager_at(&mut world, 98, 100);
    let idle = [
        villager_at(&mut world, 100, 100),
        villager_at(&mut world, 101, 100),
        villager_at(&mut world, 100, 101),
    ];
    let id = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .expect("units on the footprint do not refuse a foundation");
    let footprint = world.building(id).unwrap().footprint;
    let mut last = idle.map(|u| world.unit(u).unwrap().position);
    let mut biggest_step = 0;
    for _ in 0..4000 {
        world.advance();
        for (n, u) in idle.iter().enumerate() {
            let at = world.unit(*u).unwrap().position;
            let (dx, dy) = (
                i64::from(at.x) - i64::from(last[n].x),
                i64::from(at.y) - i64::from(last[n].y),
            );
            biggest_step = biggest_step.max(dx * dx + dy * dy);
            last[n] = at;
        }
        if world.building(id).unwrap().is_complete() {
            break;
        }
    }
    assert!(world.building(id).unwrap().is_complete());
    assert!(
        biggest_step < 512 * 512,
        "villagers walk off (ordinary movement), they are not teleported"
    );
    for u in idle {
        let tile = world.unit(u).unwrap().position.tile_floor();
        assert!(!footprint.contains(tile), "{u:?} still at {tile:?}");
    }
    assert_eq!(inside(&world, footprint), vec![]);
}

#[test]
fn an_enemy_on_a_foundation_stalls_construction_until_it_leaves() {
    let (mut world, _, _) = village();
    fixture::survey(&mut world, PlayerId(0), at(100, 100), 8);
    let builder = villager_at(&mut world, 98, 100);
    let enemy = world
        .spawn_villager(
            PlayerId(1),
            WorldPosition::from_tile_center(at(100, 100)).unwrap(),
        )
        .unwrap();
    let id = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap();
    advance(&mut world, 700);
    assert!(!world.building(id).unwrap().is_complete());
    assert!(world.unit(enemy).is_some());
    assert!(
        world.construction_work().visits < 20,
        "a blocked site must not poll its crew"
    );
    world.remove_unit(enemy);
    finish(&mut world, id);
}

#[test]
fn a_corpse_on_a_foundation_stays_dying_and_does_not_stall_the_house() {
    // Owner playtest 2026-10-30: a House placed over a fallen villager slid the
    // corpse off as an Idle unit with no hp, breaking the wire's dying rule.
    let (mut world, _, _) = village();
    fixture::survey(&mut world, PlayerId(0), at(100, 100), 8);
    let builder = villager_at(&mut world, 98, 100);
    let fallen = villager_at(&mut world, 100, 100);
    world.kill_unit(world.lookup[&fallen]);
    let corpse_at = world.unit(fallen).unwrap().position;
    let id = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap();
    for _ in 0..1500 {
        world.advance();
        if let Some(u) = world.unit(fallen) {
            assert_eq!(
                u.task,
                crate::UnitTask::Dying,
                "a corpse is never re-tasked"
            );
            assert_eq!(u.position, corpse_at, "a corpse is never moved");
        }
    }
    assert!(
        world.building(id).unwrap().is_complete(),
        "a corpse does not occupy the foundation"
    );
}

#[test]
fn a_hostile_blocker_releases_the_crew_and_prevents_extra_builders_until_clear() {
    let (mut world, _, _) = village();
    let player = PlayerId(0);
    let origin = at(100, 100);
    fixture::survey(&mut world, player, origin, 8);
    let first = villager_at(&mut world, 98, 100);
    let extra = villager_at(&mut world, 98, 101);
    let house = world
        .issue_build(player, &[first], BuildingKind::House, origin, false)
        .unwrap();
    assert_eq!(world.economy.builders.get(&first).unwrap().building, house);
    let enemy = world
        .spawn_villager(
            PlayerId(1),
            WorldPosition::from_tile_center(at(105, 100)).unwrap(),
        )
        .unwrap();
    // Model a blocker found on an already staffed foundation after a restore.
    let index = world.lookup[&enemy];
    let from = world.units[index].state.position.tile_floor();
    world.units[index].state.position = WorldPosition::from_tile_center(origin).unwrap();
    let state = world.units[index].state;
    world.track_unit_step(enemy, from, &state);
    assert!(world.issue_construct(player, &[extra], house).is_err());
    assert!(world.movement_order(extra).is_none());
    advance(&mut world, 180);
    assert!(!world.economy.builders.contains_key(&first));
    assert!(
        !world
            .economy
            .builders
            .values()
            .any(|job| job.building == house)
    );
    assert!(world.movement_order(first).is_none());
    assert_eq!(world.building(house).unwrap().work_done, 0);
    assert!(world.issue_construct(player, &[extra], house).is_err());

    world.remove_unit(enemy);
    world.issue_construct(player, &[extra], house).unwrap();
    finish(&mut world, house);
}

/// Two houses share the tile between them. The neighbour's builder works
/// pressed against this house's edge; when it is done there it stands in the
/// way without having moved, and the sleeping crew must notice.
#[test]
fn a_neighbours_builder_who_finishes_at_the_edge_wakes_the_sleeping_crew() {
    let (mut world, _, _) = village();
    let player = PlayerId(0);
    fixture::survey(&mut world, player, at(100, 100), 8);
    let neighbour = villager_at(&mut world, 99, 101);
    let builder = villager_at(&mut world, 100, 99);
    let build = |world: &mut GameWorld, who, origin| {
        world
            .issue_build(player, &[who], BuildingKind::House, origin, false)
            .unwrap()
    };
    let next_door = build(&mut world, neighbour, at(97, 101));
    advance(&mut world, 60);
    let house = build(&mut world, builder, at(100, 100));
    advance(&mut world, 60);
    let index = world.lookup[&neighbour];
    let from = world.units[index].state.position.tile_floor();
    assert_eq!(from, at(99, 101));
    world.units[index].state.position = WorldPosition {
        x: 100 * 1024 - 64,
        y: 101 * 1024 + 512,
    };
    let state = world.units[index].state;
    world.track_unit_step(neighbour, from, &state);
    advance(&mut world, 10);
    assert!(world.economy.builders.contains_key(&neighbour));
    assert!(
        !world.foundation_has_blocker(house),
        "a worker is no blocker"
    );
    finish(&mut world, next_door);
    assert!(!world.building(house).unwrap().is_complete());
    finish(&mut world, house);
    assert_eq!(
        inside(&world, world.building(house).unwrap().footprint),
        vec![]
    );
}
