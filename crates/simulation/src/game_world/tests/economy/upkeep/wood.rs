//! Buildings older than an hour cost wood (#2586).
use super::*;

use crate::WOOD_UPKEEP_PRICE_MINUTES;

const HZ: u32 = 10;
const MINUTE: u32 = 60 * HZ;

/// A village at 10 ticks a second whose Town Center costs nothing yet.
fn quiet_village() -> (GameWorld, EntityId) {
    let (mut world, _, center) = village();
    world.set_tick_hz(HZ);
    world.upkeep_starts_at(center, u64::MAX);
    (world, center)
}

fn insert(world: &mut GameWorld, kind: BuildingKind, x: i32) -> EntityId {
    let rules = kind.rules();
    let site = TileRect::from_xywh(x, 82, rules.side, rules.depth);
    world.insert_building(PLAYER, kind, site, true).unwrap()
}

fn wood(world: &GameWorld) -> u32 {
    world.player_economy(PLAYER).unwrap().stockpile.wood
}

fn set_wood(world: &mut GameWorld, wood: u32) {
    let state = world.economy.players.get_mut(&PLAYER).unwrap();
    state.stockpile.wood = wood;
}

#[test]
fn without_wood_old_buildings_train_at_half_speed_until_it_returns() {
    for sleeping in [true, false] {
        let (mut world, _) = quiet_village();
        world.economy.no_sleep = !sleeping;
        let old = insert(&mut world, BuildingKind::Barracks, 82);
        world.upkeep_starts_at(old, 0);
        set_stock(&mut world, 500, 0, 500, 0);
        // The first whole wood of the bill cannot be paid.
        while !world.wood_upkeep(PLAYER).1 {
            world.advance();
        }
        world.issue_train(PLAYER, old, UnitKind::Militia).unwrap();
        let progress =
            |world: &GameWorld| world.building(old).unwrap().production_queue[0].progress_ticks;
        let start = progress(&world);
        advance(&mut world, 100);
        assert_eq!(progress(&world) - start, 50, "sleeping {sleeping}");
        assert_eq!(wood(&world), 0);
        // Nothing is owed for the wood that was missing.
        set_wood(&mut world, 1_000);
        advance(&mut world, 10 * HZ);
        assert!(!world.wood_upkeep(PLAYER).1);
        assert!(wood(&world) >= 997, "{}", wood(&world));
        let start = progress(&world);
        advance(&mut world, 50);
        assert_eq!(progress(&world) - start, 50, "sleeping {sleeping}");
    }
}

#[test]
fn a_lost_or_captured_building_takes_its_bill_with_it() {
    let (mut world, _) = quiet_village();
    let other = PlayerId(1);
    world
        .initialize_village(other, TileCoord::new(40, 40))
        .unwrap();
    let due = |world: &GameWorld| [PLAYER, other].map(|player| world.wood_upkeep(player).0);
    let market = insert(&mut world, BuildingKind::Market, 82);
    let barracks = insert(&mut world, BuildingKind::Barracks, 92);
    world.upkeep_starts_at(market, 0);
    world.upkeep_starts_at(barracks, 0);
    let rate = |kind: BuildingKind| kind.rules().cost.wood.div_ceil(WOOD_UPKEEP_PRICE_MINUTES);
    assert!(due(&world)[0] > rate(BuildingKind::Market));
    // It keeps its age under the new owner.
    assert!(world.convert_building(barracks, other));
    assert_eq!(
        due(&world),
        [rate(BuildingKind::Market), rate(BuildingKind::Barracks)]
    );
    world.remove_building(market);
    assert_eq!(due(&world)[0], 0);
}

#[test]
fn a_save_keeps_the_free_time_the_bill_and_the_shortage() {
    let (mut world, _) = quiet_village();
    let old = insert(&mut world, BuildingKind::Market, 82);
    let new = insert(&mut world, BuildingKind::Barracks, 92);
    world.upkeep_starts_at(old, 0);
    set_wood(&mut world, 0);
    while !world.wood_upkeep(PLAYER).1 {
        world.advance();
    }
    let mut fresh = super::super::world();
    fresh.set_tick_hz(HZ);
    let (mut restored, _) = super::super::snapshot_roundtrip::roundtrip(&world, fresh);
    assert_eq!(restored.wood_upkeep(PLAYER), world.wood_upkeep(PLAYER));
    for id in [old, new] {
        let from = |world: &GameWorld| world.building(id).unwrap().upkeep_from;
        assert_eq!(from(&restored), from(&world));
    }
    for world in [&mut world, &mut restored] {
        set_wood(world, 500);
        advance(world, 3 * MINUTE);
    }
    assert_eq!(wood(&restored), wood(&world));
}
