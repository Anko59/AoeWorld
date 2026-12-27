//! Farmers who shelter, and the farms they leave meanwhile (#2968, #2981).
use super::super::buildings::villager_at;
use super::farm_rally::{corner, farm_near, farm_of, farmed, next_out, rally};
use super::*;

/// A farmer at work on a new farm `from` tiles from the corner of `beside`.
fn farmer_near(world: &mut GameWorld, beside: EntityId, from: i32) -> (EntityId, EntityId) {
    let farm = farm_near(world, beside, from);
    let at = corner(world, farm);
    let farmer = villager_at(world, at.x, at.y);
    world.issue_farm(PlayerId(0), farmer, farm).unwrap();
    (farmer, farm)
}

fn send_inside(world: &mut GameWorld, farmer: EntityId, center: EntityId) {
    world.issue_garrison(PlayerId(0), farmer, center).unwrap();
    for _ in 0..1_000 {
        world.advance();
        if world.unit(farmer).is_none() {
            return;
        }
    }
    panic!("the farmer never got inside");
}

/// The player sends another villager to `farm` with a right click.
fn give_away(world: &mut GameWorld, farm: EntityId) {
    let at = corner(world, farm);
    let other = villager_at(world, at.x, at.y);
    world.issue_farm(PlayerId(0), other, farm).unwrap();
}

#[test]
fn a_sheltered_farmer_whose_farm_is_taken_works_the_nearest_free_one() {
    let (mut world, center, taken) = farmed();
    let (farmer, farm) = farmer_near(&mut world, taken, 5);
    let farther = farm_near(&mut world, farm, 9);
    let nearer = farm_near(&mut world, farm, 5);
    send_inside(&mut world, farmer, center);
    give_away(&mut world, farm);
    world.issue_back_to_work(PlayerId(0), center).unwrap();
    assert_eq!(farm_of(&world, farmer), Some(nearer), "not {farther:?}");
}

#[test]
fn a_sheltered_farmer_whose_farm_is_taken_stays_idle_with_none_free() {
    let (mut world, center, taken) = farmed();
    let (farmer, farm) = farmer_near(&mut world, taken, 5);
    farm_near(&mut world, farm, 20);
    send_inside(&mut world, farmer, center);
    give_away(&mut world, farm);
    world.issue_back_to_work(PlayerId(0), center).unwrap();
    let out = world.unit(farmer).unwrap().position;
    advance(&mut world, 100);
    let unit = world.unit(farmer).unwrap();
    assert_eq!((unit.position, unit.task), (out, UnitTask::Idle));
}

/// The one who lost the farm comes out first, the others are still on their way.
#[test]
fn a_sheltered_farmer_does_not_take_the_farm_of_another_who_comes_out_too() {
    let (mut world, center, taken) = farmed();
    let (first, farm) = farmer_near(&mut world, taken, 5);
    let (second, own) = farmer_near(&mut world, farm, 5);
    send_inside(&mut world, first, center);
    send_inside(&mut world, second, center);
    let order: Vec<_> = world
        .building(center)
        .unwrap()
        .garrison
        .iter()
        .filter(|g| g.unit.kind != UnitKind::King)
        .map(|g| g.unit.id)
        .collect();
    assert_eq!(order, [first, second], "fixture: they leave in this order");
    give_away(&mut world, farm);
    world.issue_back_to_work(PlayerId(0), center).unwrap();
    assert_eq!(farm_of(&world, second), Some(own));
    assert_eq!(farm_of(&world, first), None);
}

#[test]
fn a_new_villager_leaves_the_farm_of_a_farmer_on_the_way_to_the_shelter() {
    let start = || {
        let (mut world, center, taken) = farmed();
        let (farmer, farm) = farmer_near(&mut world, taken, 5);
        rally(&mut world, center, farm);
        (world, center, farmer)
    };
    let (mut world, center, _) = start();
    let from = world.tick().0;
    next_out(&mut world, &[center]);
    let ticks = world.tick().0 - from;

    // The farmer leaves one tick before the new villager comes out.
    let (mut world, center, farmer) = start();
    world
        .issue_train(PlayerId(0), center, UnitKind::Villager)
        .unwrap();
    let before = world.units().count();
    advance(&mut world, u32::try_from(ticks - 1).unwrap());
    assert_eq!(world.units().count(), before, "fixture: out too early");
    world.issue_garrison(PlayerId(0), farmer, center).unwrap();
    world.advance();
    assert_eq!(world.units().count(), before + 1, "fixture: nobody is out");
    assert!(world.economy.garrison_orders.contains_key(&farmer));
    let new = world.units().map(|u| u.id).max().unwrap();
    assert_eq!(farm_of(&world, new), None);
}
