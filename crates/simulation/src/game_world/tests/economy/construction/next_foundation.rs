//! A finished builder takes the next own foundation in walking reach, whoever
//! sent it; units standing on a foundation are walked off it (#2284).
use super::super::{buildings::*, *};
use crate::game_world::economy::WorkTarget;
use aoe_core::TileRect;

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

fn house_at(world: &mut GameWorld, player: PlayerId, x: i32, y: i32) -> EntityId {
    world
        .insert_building(
            player,
            BuildingKind::House,
            TileRect::new(at(x, y), at(x + 2, y + 2)),
            false,
        )
        .unwrap()
}

fn first_house(world: &mut GameWorld, builder: EntityId) -> EntityId {
    world
        .issue_build(
            PlayerId(0),
            &[builder],
            BuildingKind::House,
            at(100, 100),
            false,
        )
        .unwrap()
}

fn lend(world: &mut GameWorld, builder: EntityId) {
    world.economy.dispatch.lent.insert(
        builder,
        (ResourceKind::Wood, WorkTarget::Farm(EntityId(u32::MAX))),
    );
}

/// A gatherer the economy lent to construction goes on to the next foundation
/// before it returns to its resource.
#[test]
fn a_lent_builder_finishing_a_house_builds_the_foundation_six_tiles_away() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let first = first_house(&mut world, builder);
    let next = house_at(&mut world, PlayerId(0), 106, 100);
    lend(&mut world, builder);
    finish(&mut world, first, 600);
    assert_eq!(world.economy.builders[&builder].building, next);
    finish(&mut world, next, 1600);
}

#[test]
fn an_ordered_builder_finishing_a_house_builds_the_foundation_six_tiles_away() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let first = first_house(&mut world, builder);
    let next = house_at(&mut world, PlayerId(0), 106, 100);
    finish(&mut world, first, 600);
    assert_eq!(world.economy.builders[&builder].building, next);
    finish(&mut world, next, 1600);
}

#[test]
fn a_lent_builder_skips_a_foundation_it_cannot_reach() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let first = first_house(&mut world, builder);
    let sealed = house_at(&mut world, PlayerId(0), 106, 100);
    for dy in -1..=2 {
        for dx in -1..=2 {
            if dx == -1 || dx == 2 || dy == -1 || dy == 2 {
                world.economy.blocked_tiles.insert(at(106 + dx, 100 + dy));
            }
        }
    }
    lend(&mut world, builder);
    finish(&mut world, first, 600);
    assert_ne!(
        world.economy.builders.get(&builder).map(|t| t.building),
        Some(sealed)
    );
    advance(&mut world, 600);
    assert_eq!(world.building(sealed).unwrap().work_done, 0);
}

/// A builder arrives while a villager and a soldier of its own player stand on
/// the next foundation: both are walked off and the house is built.
#[test]
fn a_villager_and_a_soldier_on_the_next_foundation_are_moved_off_it() {
    let (mut world, _, _) = village();
    let builder = villager_at(&mut world, 99, 100);
    let first = first_house(&mut world, builder);
    let next = house_at(&mut world, PlayerId(0), 106, 100);
    let villager = villager_at(&mut world, 106, 100);
    let soldier = world
        .spawn_militia(
            PlayerId(0),
            WorldPosition::from_tile_center(at(107, 101)).unwrap(),
        )
        .unwrap();
    finish(&mut world, first, 600);
    assert_eq!(world.economy.builders[&builder].building, next);
    finish(&mut world, next, 2400);
    let footprint = world.building(next).unwrap().footprint;
    for unit in [villager, soldier] {
        assert!(!footprint.contains(world.unit(unit).unwrap().position.tile_floor()));
    }
}

#[test]
fn an_allied_unit_on_a_foundation_is_moved_off_it() {
    let (mut world, _, _) = village();
    world.initialize_village(PlayerId(1), at(160, 160)).unwrap();
    world
        .set_diplomatic_stance(PlayerId(0), PlayerId(1), crate::DiplomaticStance::Ally)
        .unwrap();
    let builder = villager_at(&mut world, 98, 100);
    let ally = world
        .spawn_villager(
            PlayerId(1),
            WorldPosition::from_tile_center(at(100, 100)).unwrap(),
        )
        .unwrap();
    let id = first_house(&mut world, builder);
    finish(&mut world, id, 2400);
    let footprint = world.building(id).unwrap().footprint;
    assert!(!footprint.contains(world.unit(ally).unwrap().position.tile_floor()));
}
