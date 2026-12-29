//! Farmers who shelter, and the farms they leave meanwhile (#2968, #2981).
use super::super::buildings::villager_at;
use super::farm_rally::{corner, farm_near, farm_of, farmed};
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
