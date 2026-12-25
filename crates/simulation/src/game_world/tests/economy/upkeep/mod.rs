use super::{buildings::set_stock, *};

mod wood;

const PLAYER: PlayerId = PlayerId(0);
// Food per game minute: a unit's base price in food, wood, gold and stone
// divided by 30 and rounded (see `UnitKind::food_upkeep_weight`).
const SCOUT: u32 = 3;
const MILITIA: u32 = 2;
const ARCHER: u32 = 2;

#[test]
fn food_upkeep_weight_follows_the_unit_price_and_exempt_units_cost_nothing() {
    assert_eq!(UnitKind::Scout.food_upkeep_weight(), SCOUT);
    assert_eq!(UnitKind::Militia.food_upkeep_weight(), MILITIA);
    assert_eq!(UnitKind::Archer.food_upkeep_weight(), ARCHER);
    assert_eq!(UnitKind::Villager.food_upkeep_weight(), 0);
}

fn food(world: &GameWorld) -> u32 {
    world.player_economy(PLAYER).unwrap().stockpile.food
}

#[test]
fn a_market_delivery_clears_the_shortage_even_if_spent_in_the_same_tick() {
    let (mut world, _, center) = village();
    world.complete_research(PLAYER, crate::Tech::FeudalAge, &mut Vec::new());
    let mut insert = |kind, x| {
        world
            .insert_building(PLAYER, kind, TileRect::from_xywh(x, 82, 4, 4), true)
            .unwrap()
    };
    let market = insert(BuildingKind::Market, 82);
    let range = insert(BuildingKind::ArcheryRange, 92);
    set_stock(&mut world, 0, 500, 500, 0);
    let minute = world.config().tick_hz * 60;
    advance(&mut world, minute);
    assert_eq!(world.food_upkeep(PLAYER), (SCOUT, true));

    world
        .issue_market_buy(PLAYER, market, ResourceKind::Food)
        .unwrap();
    world
        .issue_train(PLAYER, center, UnitKind::Villager)
        .unwrap();
    world
        .issue_train(PLAYER, center, UnitKind::Villager)
        .unwrap();
    assert_eq!(food(&world), 0);
    assert_eq!(world.food_upkeep(PLAYER), (SCOUT, false));
    world.issue_train(PLAYER, range, UnitKind::Archer).unwrap();
}

#[test]
fn supplies_change_the_speed_of_an_attack_cooldown_in_progress() {
    let (mut world, _, _) = village();
    world.set_tick_hz(10);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 96)).unwrap();
    let attacker = world.spawn_kind(PLAYER, UnitKind::Militia, at(96)).unwrap();
    set_stock(&mut world, 0, 0, 0, 0);
    let period = world.attack_period_ticks(
        world
            .unit_stats(attacker)
            .unwrap()
            .attack_period_centiseconds,
    );
    // Scout and Militia bill 5 food a minute: the first whole food is due at 12 s.
    let first_bill = 120;
    advance(&mut world, first_bill - 8);
    let victim = world.spawn_villager(PlayerId(1), at(97)).unwrap();
    world.issue_attack(PLAYER, attacker, victim).unwrap();
    let initial_hp = world.unit(victim).unwrap().hp;
    while world.unit(victim).unwrap().hp == initial_hp && world.tick().0 < u64::from(first_bill) {
        world.advance();
    }
    let first_hit = world.tick().0 as u32;
    let hp = world.unit(victim).unwrap().hp;
    assert!(hp < initial_hp && first_hit < first_bill);

    advance(&mut world, period);
    assert_eq!(world.food_upkeep(PLAYER), (SCOUT + MILITIA, true));
    assert_eq!(world.unit(victim).unwrap().hp, hp);

    let tick = world.tick().0;
    world.economy.credit_delivery(
        PLAYER,
        CarriedResource {
            kind: ResourceKind::Food,
            amount: 10,
        },
        tick,
        10,
    );
    let slow_ticks = first_hit + period - first_bill + 1;
    let remaining = slow_ticks.div_ceil(2);
    advance(&mut world, remaining - 1);
    assert_eq!(world.unit(victim).unwrap().hp, hp);
    world.advance();
    assert!(world.unit(victim).unwrap().hp < hp);
}

#[test]
fn upkeep_charges_living_army_continuously_and_excludes_workers() {
    let (mut world, scout, _) = village();
    world.set_tick_hz(10);
    world
        .spawn_kind(
            PLAYER,
            UnitKind::Militia,
            WorldPosition::from_tile_center(TileCoord::new(95, 95)).unwrap(),
        )
        .unwrap();
    assert_eq!(world.food_upkeep(PLAYER), (SCOUT + MILITIA, false));
    let initial = food(&world);
    // Five food a minute: 4 whole food after 59.9 s, 5 at one full minute.
    advance(&mut world, 599);
    assert_eq!(food(&world), initial - 4);
    advance(&mut world, 1);
    assert_eq!(food(&world), initial - 5);
    world.kill_unit(world.lookup[&scout]);
    assert_eq!(world.food_upkeep(PLAYER), (MILITIA, false));
    advance(&mut world, 600);
    assert_eq!(food(&world), initial - 7);
}

#[test]
fn paid_upkeep_is_counted_and_stops_counting_when_the_store_is_empty() {
    let (mut world, _, _) = village();
    world.set_tick_hz(10);
    world
        .spawn_kind(
            PLAYER,
            UnitKind::Militia,
            WorldPosition::from_tile_center(TileCoord::new(95, 95)).unwrap(),
        )
        .unwrap();
    world
        .economy
        .players
        .get_mut(&PLAYER)
        .unwrap()
        .stockpile
        .food = 7;
    let paid = |world: &GameWorld| world.counters()["upkeep_food_paid"];
    let start = paid(&world);
    let minute = world.config().tick_hz * 60;
    // The starting scout and the militia bill 5 food a game minute.
    advance(&mut world, minute);
    assert_eq!(paid(&world) - start, 5);
    assert_eq!(food(&world), 2);
    // The second minute bills 5 but only 2 food is left to pay.
    advance(&mut world, minute);
    assert_eq!(paid(&world) - start, 7);
    assert_eq!(food(&world), 0);
    assert_eq!(world.food_upkeep(PLAYER), (SCOUT + MILITIA, true));
    let unpaid = paid(&world);
    advance(&mut world, minute);
    assert_eq!(paid(&world), unpaid);
}

#[test]
fn empty_stores_block_recruitment_until_food_returns() {
    let (mut world, _, center) = village();
    world.complete_research(PLAYER, crate::Tech::FeudalAge, &mut Vec::new());
    let range = world
        .insert_building(
            PLAYER,
            BuildingKind::ArcheryRange,
            TileRect::new(TileCoord::new(82, 82), TileCoord::new(85, 85)),
            true,
        )
        .unwrap();
    world
        .economy
        .players
        .get_mut(&PLAYER)
        .unwrap()
        .stockpile
        .food = 0;
    let minute = world.config().tick_hz * 60;
    advance(&mut world, minute);
    assert_eq!(world.food_upkeep(PLAYER), (SCOUT, true));
    let (resumed, _) = super::super::snapshot_roundtrip::roundtrip(&world, super::super::world());
    assert_eq!(resumed.food_upkeep(PLAYER), (SCOUT, true));
    // Starving ticks so far survive the save; the minute now starves from 20 s on.
    assert!(world.player_economy(PLAYER).unwrap().upkeep_slow_ticks > 0);
    assert_eq!(
        resumed.player_economy(PLAYER).unwrap().upkeep_slow_ticks,
        world.player_economy(PLAYER).unwrap().upkeep_slow_ticks
    );
    assert_eq!(
        world.issue_train(PLAYER, range, UnitKind::Archer),
        Err(EconomyError::InsufficientFood)
    );

    world
        .economy
        .players
        .get_mut(&PLAYER)
        .unwrap()
        .stockpile
        .food = 200;
    assert_eq!(world.food_upkeep(PLAYER), (SCOUT, false));
    world
        .issue_train(PLAYER, center, UnitKind::Villager)
        .unwrap();
    world.issue_train(PLAYER, range, UnitKind::Archer).unwrap();
}

#[test]
fn upkeep_fraction_survives_save_and_a_clock_change() {
    let (mut world, _, _) = village();
    world.set_tick_hz(10);
    advance(&mut world, 597);
    let initial = food(&world);
    let mut fresh = super::super::world();
    fresh.set_tick_hz(20);
    let (mut restored, report) = super::super::snapshot_roundtrip::roundtrip(&world, fresh);
    assert_eq!(report.units_lost, 0);
    assert_eq!(restored.food_upkeep(PLAYER), (SCOUT, false));
    advance(&mut restored, 5);
    assert_eq!(food(&restored), initial);
    advance(&mut restored, 1);
    assert_eq!(food(&restored), initial - 1);
}

#[test]
fn a_sheltered_archer_still_costs_food_after_loading() {
    let (mut world, _, _) = village();
    let tower = world
        .insert_building(
            PLAYER,
            BuildingKind::WatchTower,
            TileRect::from_xywh(100, 100, 1, 1),
            true,
        )
        .unwrap();
    let archer = world
        .spawn_kind(
            PLAYER,
            UnitKind::Archer,
            WorldPosition::from_tile_center(TileCoord::new(99, 100)).unwrap(),
        )
        .unwrap();
    world.issue_garrison(PLAYER, archer, tower).unwrap();
    world.advance();
    assert!(world.unit(archer).is_none());
    assert_eq!(world.food_upkeep(PLAYER), (SCOUT + ARCHER, false));

    let (mut restored, _) =
        super::super::snapshot_roundtrip::roundtrip(&world, super::super::world());
    let initial = food(&restored);
    let half_minute = restored.config().tick_hz * 30;
    advance(&mut restored, half_minute);
    assert_eq!(restored.food_upkeep(PLAYER), (SCOUT + ARCHER, false));
    assert_eq!(food(&restored), initial - 2);
}
