//! Buildings older than an hour cost wood (#2586).
use super::*;
use crate::civilisation::{BuildingBaseline, CivilisationRules, ImportedBuilding};
use crate::{
    Age, Stockpile, WOOD_UPKEEP_FREE_MINUTES, WOOD_UPKEEP_LEAVES, WOOD_UPKEEP_PRICE_MINUTES,
};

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
fn a_building_is_free_for_an_hour_then_costs_two_percent_of_its_price_a_minute() {
    let (mut world, _) = quiet_village();
    let barracks = insert(&mut world, BuildingKind::Barracks, 82);
    let free = WOOD_UPKEEP_FREE_MINUTES * u64::from(MINUTE);
    assert_eq!(world.building(barracks).unwrap().upkeep_from, Some(free));
    // Skip to the last seconds of the hour: nothing is due before.
    world.tick.0 = free - 20;
    set_wood(&mut world, 100);
    advance(&mut world, 19);
    assert_eq!((wood(&world), world.wood_upkeep(PLAYER)), (100, (0, false)));
    advance(&mut world, 1);
    let price = BuildingKind::Barracks.rules().cost.wood;
    let rate = price.div_ceil(WOOD_UPKEEP_PRICE_MINUTES);
    assert_eq!(world.wood_upkeep(PLAYER), (rate, false));
    // After as many minutes as it takes to pay the price once more, exactly that is gone.
    set_wood(&mut world, 1_000);
    advance(&mut world, WOOD_UPKEEP_PRICE_MINUTES * MINUTE);
    assert_eq!(wood(&world), 1_000 - price);
}

#[test]
fn homes_camps_farms_barriers_and_foundations_never_cost_wood() {
    let (mut world, _) = quiet_village();
    for kind in BuildingKind::ALL {
        let free = world.upkeep_price(PLAYER, kind) == 0;
        let exempt = kind.is_wall()
            || kind.is_gate()
            || matches!(
                kind,
                BuildingKind::House
                    | BuildingKind::Mill
                    | BuildingKind::LumberCamp
                    | BuildingKind::MiningCamp
                    | BuildingKind::Farm
                    | BuildingKind::FishTrap
                    | BuildingKind::Road
                    | BuildingKind::Bridge
            );
        assert_eq!(free, exempt || kind.rules().cost.wood == 0, "{kind:?}");
    }
    let rules = BuildingKind::Barracks.rules();
    let site = TileRect::from_xywh(82, 82, rules.side, rules.depth);
    let foundation = world
        .insert_building(PLAYER, BuildingKind::Barracks, site, false)
        .unwrap();
    assert_eq!(world.building(foundation).unwrap().upkeep_from, None);
}

/// The Folwark, Mule Cart and Settlement replace the mill or camp their
/// civilisation lacks.
#[test]
fn an_imported_drop_off_is_as_free_as_a_mill_and_other_imported_buildings_pay() {
    // A civilisation is chosen before its village stands.
    let mut world = world();
    let kinds = [0, 1].map(|slot| BuildingKind::from_imported_slot(slot).unwrap());
    let mut rules = CivilisationRules::new(1);
    for (kind, takes_food) in kinds.into_iter().zip([true, false]) {
        rules.add_imported_building(
            kind,
            ImportedBuilding {
                native_id: 3200,
                name: "Storehouse".into(),
                age: Age::Dark,
                baseline: BuildingBaseline {
                    cost: Stockpile {
                        wood: 100,
                        ..Default::default()
                    },
                    seconds: 1,
                    hp: 100,
                    los: 4,
                    footprint: [2, 2],
                    melee_armour: 0,
                    pierce_armour: 0,
                    attack: None,
                },
                required: None,
                population_support: 0,
                garrison: 0,
                accepts: [takes_food, false, false, false],
                shoreline: false,
                projectile: None,
            },
        );
    }
    world.set_civilisation_rules(PLAYER, rules).unwrap();
    assert_eq!(kinds.map(|kind| world.upkeep_price(PLAYER, kind)), [0, 100]);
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

/// A realm whose bill is above its income must still be able to lay a farm.
/// New villagers are the way out of the shortage.
#[test]
fn an_old_town_center_keeps_its_pace_without_wood() {
    let (mut world, center) = quiet_village();
    world.upkeep_starts_at(center, 0);
    set_stock(&mut world, 500, 0, 0, 0);
    while !world.wood_upkeep(PLAYER).1 {
        world.advance();
    }
    world
        .issue_train(PLAYER, center, UnitKind::Villager)
        .unwrap();
    advance(&mut world, 100);
    let queue = &world.building(center).unwrap().production_queue;
    assert_eq!(queue[0].progress_ticks, 100);
}

#[test]
fn upkeep_leaves_the_wood_for_a_farm_or_a_camp() {
    let (mut world, _) = quiet_village();
    let old = insert(&mut world, BuildingKind::Market, 82);
    world.upkeep_starts_at(old, 0);
    set_wood(&mut world, WOOD_UPKEEP_LEAVES + 2);
    advance(&mut world, 2 * MINUTE);
    assert_eq!(wood(&world), WOOD_UPKEEP_LEAVES);
    assert!(world.wood_upkeep(PLAYER).1);
    set_wood(&mut world, 60);
    advance(&mut world, MINUTE);
    assert_eq!(wood(&world), 60);
    for kind in [BuildingKind::Farm, BuildingKind::LumberCamp] {
        assert!(kind.rules().cost.wood <= WOOD_UPKEEP_LEAVES, "{kind:?}");
    }
}

#[test]
fn a_new_building_keeps_its_pace_while_old_ones_go_unpaid() {
    let (mut world, center) = quiet_village();
    let old = insert(&mut world, BuildingKind::Market, 82);
    world.upkeep_starts_at(old, 0);
    set_stock(&mut world, 500, 0, 0, 0);
    while !world.wood_upkeep(PLAYER).1 {
        world.advance();
    }
    world
        .issue_train(PLAYER, center, UnitKind::Villager)
        .unwrap();
    advance(&mut world, 100);
    let queue = &world.building(center).unwrap().production_queue;
    assert_eq!(queue[0].progress_ticks, 100);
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

#[test]
fn an_upgraded_building_keeps_its_age_and_its_bill() {
    let (mut world, _) = quiet_village();
    let [old, young] = [82, 90].map(|x| insert(&mut world, BuildingKind::WatchTower, x));
    world.upkeep_starts_at(old, 0);
    let state = |world: &GameWorld| {
        [old, young].map(|id| {
            let building = world.building(id).unwrap();
            (building.upkeep_from, building.upkeep_price)
        })
    };
    let (before, bill) = (state(&world), world.wood_upkeep(PLAYER));
    assert!(bill.0 > 0);
    world.complete_research(PLAYER, crate::Tech::GuardTower, &mut Vec::new());
    for id in [old, young] {
        assert_eq!(world.building(id).unwrap().kind, BuildingKind::GuardTower);
    }
    // Both towers have the same price.
    assert_eq!((state(&world), world.wood_upkeep(PLAYER)), (before, bill));
}

/// A village is laid before the server gives a fresh world its pace.
#[test]
fn the_free_hour_is_an_hour_at_whatever_pace_the_game_starts() {
    let (mut world, _, center) = village();
    for hz in [HZ, 20, 5] {
        world.set_tick_hz(hz);
        assert_eq!(
            world.building(center).unwrap().upkeep_from,
            Some(WOOD_UPKEEP_FREE_MINUTES * 60 * u64::from(hz))
        );
    }
}
