use super::{buildings::set_stock, *};

mod wood;

const PLAYER: PlayerId = PlayerId(0);
// Food per game minute: a unit's base price in food, wood, gold and stone
// divided by 30 and rounded (see `UnitKind::food_upkeep_weight`).
const SCOUT: u32 = 3;
const MILITIA: u32 = 2;

fn food(world: &GameWorld) -> u32 {
    world.player_economy(PLAYER).unwrap().stockpile.food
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
