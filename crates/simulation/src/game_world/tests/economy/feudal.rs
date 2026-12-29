//! Feudal economy regressions, pinned to the DE values cited in docs/economy.md.
use super::buildings::{finish, set_stock, villager_at};
use super::*;
use crate::{Age, Tech, building_combat};

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

fn rich(world: &mut GameWorld) {
    set_stock(world, 10_000, 10_000, 10_000, 10_000);
}

fn built(world: &mut GameWorld, kind: BuildingKind, x: i32) -> EntityId {
    let worker = villager_at(world, x - 1, 100);
    fixture::survey(world, PlayerId(0), at(x + 1, 101), 3);
    let id = world
        .issue_build(PlayerId(0), &[worker], kind, at(x, 100), false)
        .unwrap();
    finish(world, id, 4000);
    id
}

fn age_up(world: &mut GameWorld, center: EntityId) {
    built(world, BuildingKind::LumberCamp, 80);
    built(world, BuildingKind::Mill, 90);
    world
        .issue_research(PlayerId(0), center, Tech::FeudalAge)
        .unwrap();
    advance(world, 130 * world.config.tick_hz);
    assert_eq!(world.player_economy(PlayerId(0)).unwrap().age, Age::Feudal);
}

#[test]
fn watch_tower_shoots_enemies_with_pierce_armour_range_minimum_and_reload() {
    let arrow = building_combat(BuildingKind::WatchTower).attack.unwrap();
    assert_eq!(
        (
            arrow.attack,
            arrow.min_range,
            arrow.range,
            arrow.period_centiseconds
        ),
        (5, 1, 8, 200)
    );
    let (mut world, _, center) = village();
    rich(&mut world);
    age_up(&mut world, center);
    let tower = built(&mut world, BuildingKind::WatchTower, 130);
    let enemy = world
        .spawn_militia(
            PlayerId(1),
            WorldPosition::from_tile_center(at(137, 100)).unwrap(),
        )
        .unwrap();
    let friend = villager_at(&mut world, 132, 100);
    world.units[world.lookup[&enemy]].state.stance = aoe_core::CombatStance::NoAttack;
    world.advance();
    assert_eq!(world.unit(enemy).unwrap().hp, 40, "arrow must travel first");
    advance(&mut world, 20);
    assert_eq!(world.unit(enemy).unwrap().hp, 36); // 5 pierce - 1 armour
    assert_eq!(world.unit(enemy).unwrap().last_hit.unwrap().attacker, tower);
    assert_eq!(world.unit(friend).unwrap().hp, 25);
    advance(&mut world, 19);
    assert_eq!(world.unit(enemy).unwrap().hp, 36);
    advance(&mut world, 21);
    assert_eq!(world.unit(enemy).unwrap().hp, 32);
    let too_close = world
        .spawn_militia(
            PlayerId(1),
            WorldPosition::new(131 * 1024, 100 * 1024 + 512),
        )
        .unwrap();
    let too_far = world
        .spawn_militia(
            PlayerId(1),
            WorldPosition::from_tile_center(at(139, 100)).unwrap(),
        )
        .unwrap();
    for id in [too_close, too_far] {
        world.units[world.lookup[&id]].state.stance = aoe_core::CombatStance::NoAttack;
    }
    advance(&mut world, 40);
    assert_eq!(world.unit(too_close).unwrap().hp, 40);
    assert_eq!(world.unit(too_far).unwrap().hp, 40);
}

#[test]
fn watch_tower_does_not_acquire_an_enemy_outside_player_visibility() {
    let (mut world, _, center) = village();
    rich(&mut world);
    age_up(&mut world, center);
    let tower = built(&mut world, BuildingKind::WatchTower, 130);
    let enemy = world
        .spawn_militia(
            PlayerId(1),
            WorldPosition::from_tile_center(at(135, 100)).unwrap(),
        )
        .unwrap();
    world.update_observer(tower, Some((PlayerId(0), at(130, 100), 1)));
    assert!(!world.unit_visible_to(PlayerId(0), enemy));
    advance(&mut world, 80);
    assert_eq!(world.unit(enemy).unwrap().hp, 40);
    world.update_building_vision(tower);
    advance(&mut world, 16);
    assert!(world.unit(enemy).unwrap().hp < 40);
}
