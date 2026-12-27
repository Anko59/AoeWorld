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
fn a_building_at_zero_hit_points_is_destroyed_and_frees_its_tiles() {
    let (mut world, _, town) = two_centers();
    world.destroy_building(town);
    let theirs = world
        .insert_building(
            PlayerId(1),
            BuildingKind::Barracks,
            TileRect::from_xywh(120, 60, 3, 3),
            true,
        )
        .unwrap();
    assert_eq!(
        world.player_economy(PlayerId(1)).unwrap().population_used,
        0
    );
    assert!(!world.tile_passable(TileCoord::new(121, 61)));
    world.building_mut(theirs).unwrap().hp = 2;
    let militia = world.spawn_militia(PlayerId(0), at(118, 62)).unwrap();
    world.issue_attack(PlayerId(0), militia, theirs).unwrap();
    ticks_until(&mut world, 400, |w| w.building(theirs).is_none());
    assert!(world.tile_passable(TileCoord::new(121, 61)));
    assert_eq!(
        world.player_economy(PlayerId(1)).unwrap().population_used,
        0
    );
    assert_eq!(world.buildings().count(), 1);
    let militia = world.unit(militia).unwrap();
    assert_eq!(
        (militia.attack_target, militia.task),
        (None, UnitTask::Idle)
    );
    // The freed tiles are walkable again.
    world.issue_move(militia.id, at(122, 62)).unwrap();
    advance(&mut world, 100);
    assert_eq!(world.unit(militia.id).unwrap().position, at(122, 62));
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

#[test]
fn destroying_a_house_uses_its_armour_without_changing_population() {
    let (mut world, _, _) = two_centers();
    world
        .economy
        .players
        .get_mut(&PlayerId(1))
        .unwrap()
        .stockpile
        .wood = 25;
    let builder = world.spawn_villager(PlayerId(1), at(99, 100)).unwrap();
    let house = world
        .issue_build(
            PlayerId(1),
            &[builder],
            BuildingKind::House,
            TileCoord::new(100, 100),
            false,
        )
        .unwrap();
    advance(&mut world, 600);
    assert!(world.building(house).unwrap().is_complete());
    assert_eq!(
        world.player_economy(PlayerId(1)).unwrap().population_used,
        1
    );
    assert!(!world.tile_passable(TileCoord::new(100, 100)));
    world.building_mut(house).unwrap().hp = 4;
    let enemy = world.spawn_militia(PlayerId(0), at(99, 101)).unwrap();
    world.issue_attack(PlayerId(0), enemy, house).unwrap();
    world.advance();
    assert!(world.building(house).is_none());
    assert!(world.tile_passable(TileCoord::new(100, 100)));
    assert_eq!(
        world.player_economy(PlayerId(1)).unwrap().population_used,
        1
    );
}
