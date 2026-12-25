//! Many villagers sent to one small foundation must all get to work.
use super::*;

/// Builders start crowded on the footprint's edge, on it, and on one tile.
fn crowd(world: &mut GameWorld, count: i32) -> Vec<EntityId> {
    (0..count)
        .map(|i| match i % 3 {
            0 => villager_at(world, 100 + i % 2, 100 + (i / 2) % 2),
            1 => villager_at(world, 99, 100 + i % 2),
            _ => villager_at(world, 98, 99),
        })
        .collect()
}

#[test]
fn a_crowd_ordered_onto_one_house_starts_and_finishes_it() {
    for count in [8, 10, 12] {
        let (mut world, _, _) = village();
        fixture::survey(&mut world, PlayerId(0), at(100, 100), 8);
        let builders = crowd(&mut world, count);
        let id = world
            .issue_build(
                PlayerId(0),
                &builders,
                BuildingKind::House,
                at(100, 100),
                false,
            )
            .unwrap();
        let mut started = None;
        for tick in 1..=1200 {
            world.advance();
            if started.is_none() && world.building(id).unwrap().progress_permille() > 0 {
                started = Some(tick);
            }
            if world.building(id).unwrap().is_complete() {
                break;
            }
        }
        assert!(
            started.is_some_and(|t| t <= 200),
            "x{count}: first progress at {started:?}"
        );
        assert!(world.building(id).unwrap().is_complete(), "x{count}");
    }
}

/// A working builder crowded to within movement's edge clearance of the
/// footprint (not on it) must not stop the work for everyone.
#[test]
fn a_builder_pressed_against_the_edge_does_not_stall_the_house() {
    let (mut world, _, _) = village();
    fixture::survey(&mut world, PlayerId(0), at(100, 100), 8);
    let builders = (0..6)
        .map(|i| villager_at(&mut world, 97 + i % 3, 99 + i / 3))
        .collect::<Vec<_>>();
    let id = world
        .issue_build(
            PlayerId(0),
            &builders,
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap();
    let footprint = world.building(id).unwrap().footprint;
    while world.building(id).unwrap().progress_permille() < 200 {
        world.advance();
    }
    let pushed = builders
        .iter()
        .copied()
        .find(|b| world.unit(*b).unwrap().position.x < footprint.min.x * 1024)
        .unwrap();
    let index = world.lookup[&pushed];
    let from = world.units[index].state.position.tile_floor();
    let y = world.units[index].state.position.y;
    world.units[index].state.position = WorldPosition::new(footprint.min.x * 1024 - 60, y);
    let state = world.units[index].state;
    world.track_unit_step(pushed, from, &state);
    let before = world.building(id).unwrap().progress_permille();
    for _ in 0..40 {
        world.advance();
    }
    let after = world.building(id).unwrap().progress_permille();
    assert!(after > before + 10, "{before} -> {after}");
}

/// Seed 17 of the scale scene (#2646): a colleague works on the builder's spot,
/// and the builder overlaps a body beside him. He must get another spot.
#[test]
fn a_wedged_builder_hands_back_a_spot_another_works_on() {
    let (mut world, _, _) = village();
    fixture::survey(&mut world, PlayerId(0), at(120, 120), 8);
    let near = WorldPosition::from_tile_center(at(124, 120)).unwrap();
    let helper = world.spawn_villager(PlayerId(0), near).unwrap();
    let house = BuildingKind::House;
    let site = world
        .issue_build(PlayerId(0), &[helper], house, at(120, 120), false)
        .unwrap();
    for _ in 0..200 {
        world.advance();
        if world.unit(helper).unwrap().task == UnitTask::Building {
            break;
        }
    }
    let working = world.unit(helper).unwrap();
    assert_eq!(working.task, UnitTask::Building);
    let spot = working.position;
    let from = WorldPosition::new(spot.x + 500, spot.y);
    let builder = world.spawn_villager(PlayerId(0), from).unwrap();
    world
        .spawn_villager(PlayerId(1), WorldPosition::new(from.x + 290, from.y + 60))
        .unwrap();
    world
        .issue_construct(PlayerId(0), &[builder], site)
        .unwrap();
    world.issue_task_move(builder, spot).unwrap();
    let index = world.lookup[&builder];
    for blocked in 0..64 {
        assert!(
            !world.settle_obstructed_unit(index),
            "handed back after {blocked} blocked ticks, before the squeeze had its time"
        );
        world.tick.0 += 1;
        world.record_unit_obstruction(index);
    }
    assert!(
        world.settle_obstructed_unit(index),
        "still waiting for the taken spot"
    );
    assert!(world.movement_order(builder).is_none());
    assert!(
        world.economy.builders.contains_key(&builder),
        "keeps his job"
    );
}
