//! Whoever its owner sent to lay a Farm works it in the end, whoever helped and
//! whatever was built in between (#2363).
use super::super::{buildings::*, *};
use crate::game_world::economy::WorkTarget;
use aoe_core::TileRect;

const NOBODY: EntityId = EntityId(u32::MAX);

fn site(world: &mut GameWorld, kind: BuildingKind, x: i32, side: i32) -> EntityId {
    let rect = TileRect::from_xywh(x, 100, side, side);
    world
        .insert_building(PlayerId(0), kind, rect, false)
        .unwrap()
}

/// Its farmer, if exactly one villager works or walks to it.
fn farmer(world: &GameWorld, farm: EntityId) -> Option<EntityId> {
    let fields = WorkTarget::Farm(farm);
    (world.economy.gatherers.occupied(fields, NOBODY) == 1)
        .then(|| {
            let mut all = world.units().filter(|u| u.kind == UnitKind::Villager);
            all.find(|u| world.economy.gatherers.occupied(fields, u.id) == 0)
        })?
        .map(|u| u.id)
}

/// As in the owner's towns: ordered helpers beside the new farm help with it and
/// go on to the house and the mill, and another comes by for the mill. The one
/// with the order becomes the farmer, whether its number is the lowest or the
/// highest, and none of the others stands about while a foundation is open.
#[test]
fn the_villager_with_the_order_works_the_farm_its_helpers_helped_to_lay() {
    for last in [false, true] {
        let (mut world, _, _) = village();
        world.set_human_seats(&[PlayerId(0)]);
        let first = villager_at(&mut world, 99, 100);
        let mut crowd: Vec<_> = (0..5)
            .map(|n| villager_at(&mut world, 98, 98 + n))
            .collect();
        crowd.push(first);
        crowd.sort();
        let ordered = crowd[if last { crowd.len() - 1 } else { 0 }];
        let farm = site(&mut world, BuildingKind::Farm, 100, 5);
        let house = site(&mut world, BuildingKind::House, 106, 2);
        let mill = site(&mut world, BuildingKind::Mill, 110, 2);
        world
            .issue_construct(PlayerId(0), &[ordered], farm)
            .unwrap();
        let helpers = crowd
            .iter()
            .copied()
            .filter(|&id| id != ordered)
            .collect::<Vec<_>>();
        world.issue_construct(PlayerId(0), &helpers, farm).unwrap();
        finish(&mut world, farm, 1600);
        assert_eq!(farmer(&world, farm), Some(ordered));
        advance(&mut world, 5);
        for helper in crowd.iter().filter(|&&id| id != ordered) {
            assert!(world.economy.builders.contains_key(helper), "last: {last}");
        }
        let passer = villager_at(&mut world, 112, 104);
        world.issue_construct(PlayerId(0), &[passer], mill).unwrap();
        for next in [house, mill] {
            if !world.building(next).unwrap().is_complete() {
                finish(&mut world, next, 1600);
            }
        }
        advance(&mut world, 400);
        assert_eq!(farmer(&world, farm), Some(ordered), "last: {last}");
        assert_eq!(world.unit(ordered).unwrap().task, UnitTask::Farming);
    }
}

/// While its villager builds the house beside it, the new farm is not free for
/// the idle villager of the Steward.
#[test]
fn a_steward_leaves_a_new_farm_to_the_villager_that_is_coming_back() {
    let (mut world, _, _) = village();
    let farm = site(&mut world, BuildingKind::Farm, 100, 5);
    let builder = villager_at(&mut world, 99, 100);
    world
        .issue_construct(PlayerId(0), &[builder], farm)
        .unwrap();
    let house = site(&mut world, BuildingKind::House, 108, 2);
    world
        .economy
        .builders
        .get_mut(&builder)
        .unwrap()
        .queue
        .push(house);
    finish(&mut world, farm, 1600);
    assert_eq!(world.economy.builders[&builder].building, house);
    let other = villager_at(&mut world, 99, 106);
    assert!(world.farm_kept(farm, other));
    assert!(!world.farm_kept(farm, builder));
    finish(&mut world, house, 1600);
    advance(&mut world, 400);
    assert_eq!(farmer(&world, farm), Some(builder));
    // The owner's next order gives the farm up.
    let away = WorldPosition::from_tile_center(TileCoord::new(90, 100)).unwrap();
    world.issue_move(builder, away).unwrap();
    assert!(!world.farm_kept(farm, other));
}

/// Shift-clicked behind the farm, the house is built and the farm is not lost.
#[test]
fn a_house_ordered_behind_the_farm_does_not_take_the_farm_away() {
    let (mut world, _, _) = village();
    let ordered = villager_at(&mut world, 99, 100);
    let farm = site(&mut world, BuildingKind::Farm, 100, 5);
    world
        .issue_construct(PlayerId(0), &[ordered], farm)
        .unwrap();
    let origin = TileCoord::new(106, 100);
    set_stock(&mut world, 0, 1000, 0, 0);
    fixture::survey(&mut world, PlayerId(0), origin, 6);
    let house = world
        .issue_build(PlayerId(0), &[ordered], BuildingKind::House, origin, true)
        .unwrap();
    let helpers: Vec<_> = (0..3)
        .map(|n| villager_at(&mut world, 99, 101 + n))
        .collect();
    world.issue_construct(PlayerId(0), &helpers, farm).unwrap();
    finish(&mut world, farm, 1600);
    if !world.building(house).unwrap().is_complete() {
        finish(&mut world, house, 1600);
    }
    advance(&mut world, 400);
    assert_eq!(farmer(&world, farm), Some(ordered));
}
