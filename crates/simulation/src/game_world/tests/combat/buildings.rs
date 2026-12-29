//! Buildings take damage like units and the unit-cost hook for the Barracks.
use super::*;
use crate::BuildingKind;

fn two_centers() -> (GameWorld, EntityId, EntityId) {
    let mut world = world();
    let ours = world
        .place_town_center(PlayerId(0), TileCoord::new(60, 60))
        .unwrap();
    let theirs = world
        .place_town_center(PlayerId(1), TileCoord::new(120, 60))
        .unwrap();
    (world, ours, theirs)
}

#[test]
fn attack_and_construct_orders_replace_each_other_without_resuming_old_work() {
    let (mut world, _, _) = two_centers();
    world
        .economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile
        .wood = 25;
    // Touching the site's west side: work starts without a step.
    let beside = aoe_core::WorldPosition::new(100 * 1024 - 213, 100 * 1024 + 512);
    let builder = world.spawn_villager(PlayerId(0), beside).unwrap();
    let house = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            TileCoord::new(100, 100),
            false,
        )
        .unwrap();
    advance(&mut world, 2);
    assert_eq!(world.unit(builder).unwrap().task, UnitTask::Building);
    let work = world.building(house).unwrap().work_done;
    // Keep the attacker off the builder's reserved work tile. This exercises
    // order replacement rather than forcing an occupied-work-spot reroute.
    let enemy = world.spawn_militia(PlayerId(1), at(99, 99)).unwrap();
    assert_ne!(
        world.unit(enemy).unwrap().position.tile_floor(),
        world.unit(builder).unwrap().position.tile_floor()
    );
    world.issue_attack(PlayerId(0), builder, enemy).unwrap();
    assert!(!world.economy.builders.contains_key(&builder));
    advance(&mut world, 2);
    assert_eq!(world.building(house).unwrap().work_done, work);
    world
        .issue_construct(PlayerId(0), &[builder], house)
        .unwrap();
    assert!(!world.combat.attackers.contains_key(&builder));
    assert_eq!(world.unit(builder).unwrap().attack_target, None);
    advance(&mut world, 2);
    assert!(world.building(house).unwrap().work_done > work);
}

#[test]
fn working_builders_do_not_retaliate_and_death_releases_their_job() {
    let (mut world, _, _) = two_centers();
    world
        .economy
        .players
        .get_mut(&PlayerId(0))
        .unwrap()
        .stockpile
        .wood = 25;
    // Touching the site's west side: work starts without a step.
    let beside = aoe_core::WorldPosition::new(100 * 1024 - 213, 100 * 1024 + 512);
    let builder = world.spawn_villager(PlayerId(0), beside).unwrap();
    let house = world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            TileCoord::new(100, 100),
            false,
        )
        .unwrap();
    advance(&mut world, 2);
    // Adjacent combat must not rely on spawning both units on one work tile.
    let enemy = world.spawn_militia(PlayerId(1), at(99, 99)).unwrap();
    assert_ne!(
        world.unit(enemy).unwrap().position.tile_floor(),
        world.unit(builder).unwrap().position.tile_floor()
    );
    world.issue_attack(PlayerId(1), enemy, builder).unwrap();
    world.advance();
    assert_eq!(world.unit(builder).unwrap().task, UnitTask::Building);
    assert_eq!(world.unit(builder).unwrap().attack_target, None);
    assert_eq!(world.unit(enemy).unwrap().hp, 40);
    ticks_until(&mut world, 400, |w| w.unit(builder).unwrap().hp == 0);
    assert!(!world.economy.builders.contains_key(&builder));
    let work = world.building(house).unwrap().work_done;
    advance(&mut world, 2);
    assert_eq!(world.building(house).unwrap().work_done, work);
}
