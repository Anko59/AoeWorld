use super::*;

fn stocked(food_in_store: u32, hz: u32) -> GameWorld {
    let (mut world, _, _) = village();
    world.set_tick_hz(hz);
    set_stock(&mut world, food_in_store, 0, 0, 0);
    world
}

#[test]
fn only_the_part_above_the_limit_spoils_and_the_same_at_every_tick_rate() {
    let spent = |stored: u32, hz: u32| {
        let mut world = stocked(stored, hz);
        advance(&mut world, 60 * hz);
        stored - food(&world)
    };
    // The Scout alone eats 3 a minute, and nothing else leaves this store.
    assert_eq!(spent(15_000, 10), SCOUT);
    let slow = spent(120_000, 10);
    assert!((4_800..=5_010).contains(&slow), "{slow}");
    assert_eq!(spent(120_000, 20), slow);
}

#[test]
fn a_large_army_may_store_ten_minutes_of_its_bill() {
    assert_eq!(aoe_core::food_spoil_per_minute(20_000, 2_000), 0);
    assert_eq!(aoe_core::food_spoil_per_minute(30_000, 2_000), 500);
    assert_eq!(aoe_core::food_spoil_per_minute(15_000, 0), 0);
    assert_eq!(aoe_core::food_spoil_per_minute(20_500_000, 5), 1_024_000);
    let second = |s| u64::from(aoe_core::food_spoiled_in_second(21_000, 0, s));
    assert_eq!((0..6_000).map(second).sum::<u64>(), 5_000);
}
