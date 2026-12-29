//! Many villagers sent to one small foundation must all get to work.
use super::*;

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
