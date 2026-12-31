//! Farms: they need a mill, hold 140 food on 5x5 tiles, take one farmer and then vanish.
use super::{buildings::*, *};
mod group_builders;
mod unwatched;
mod yields;

fn at(x: i32, y: i32) -> TileCoord {
    TileCoord::new(x, y)
}

fn completed_farm(world: &mut GameWorld) -> EntityId {
    world
        .insert_building(
            PlayerId(0),
            BuildingKind::Farm,
            aoe_core::TileRect::from_xywh(100, 100, 5, 5),
            true,
        )
        .unwrap()
}

#[test]
fn farm_food_progress_survives_saving_at_another_tick_rate() {
    let mut saved = world();
    saved.set_tick_hz(10);
    let farm = completed_farm(&mut saved);
    advance(&mut saved, 30);
    assert_eq!(saved.deplete_farm(farm, 1), Some((1, 139)));
    advance(&mut saved, 14);
    assert_eq!(saved.farm_food_ready(farm, 1), Some(0));

    let (mut restored, report) =
        crate::game_world::tests::snapshot_roundtrip::roundtrip(&saved, world());
    assert_eq!(report.buildings_lost, 0);
    assert_eq!(restored.farm_food_ready(farm, 1), Some(0));
    advance(&mut restored, 11);
    assert_eq!(restored.farm_food_ready(farm, 1), Some(0));
    restored.advance();
    assert_eq!(restored.farm_food_ready(farm, 1), Some(1));
}

pub(super) fn mill_and_farm() -> (GameWorld, EntityId, EntityId, EntityId) {
    let (mut world, scout, _) = village();
    // Track the farm's gross deliveries in a village with no army expenses.
    world.kill_unit(world.lookup[&scout]);
    world.remove_unit(scout);
    set_stock(&mut world, 0, 1000, 0, 0);
    let worker = villager_at(&mut world, 99, 100);
    let farm_site = at(103, 100);
    assert_eq!(
        world.issue_build(PlayerId(0), &[worker], BuildingKind::Farm, farm_site, false),
        Err(EconomyError::RequirementMissing)
    );
    let mill = world
        .issue_build(
            PlayerId(0),
            &[worker],
            BuildingKind::Mill,
            at(100, 100),
            false,
        )
        .unwrap();
    // An unfinished mill does not satisfy the requirement.
    assert_eq!(
        world.issue_build(PlayerId(0), &[worker], BuildingKind::Farm, farm_site, false),
        Err(EconomyError::RequirementMissing)
    );
    finish(&mut world, mill, 800);
    // The 5x5 footprint's far corner lies 2.8 tiles from its centre.
    fixture::survey(&mut world, PlayerId(0), at(105, 102), 3);
    let farm = world
        .issue_build(PlayerId(0), &[worker], BuildingKind::Farm, farm_site, false)
        .unwrap();
    (world, worker, mill, farm)
}

#[test]
fn a_farm_takes_one_farmer_depletes_and_is_removed_when_exhausted() {
    let (mut world, worker, mill, farm) = mill_and_farm();
    finish(&mut world, farm, 700);
    let second = villager_at(&mut world, 104, 104);
    assert_eq!(
        world.issue_farm(PlayerId(0), second, farm),
        Err(EconomyError::FarmUnavailable),
        "the builder already works it"
    );
    advance(&mut world, 20 * 60);
    assert!(stock(&world).0 > 0, "the farmer delivers to the mill");
    let remaining = world.building(farm).unwrap().food_remaining.unwrap();
    assert!(remaining < 140 && remaining > 0);
    let mut ticks = 0;
    while world.building(farm).is_some() {
        world.advance();
        ticks += 1;
        assert!(ticks < 20_000, "the farm must run dry");
    }
    // Every one of the 140 units reached the stockpile, and the farmer rests.
    assert_eq!(stock(&world).0, 140);
    assert_eq!(world.unit(worker).unwrap().task, UnitTask::Idle);
    assert!(world.unit(worker).unwrap().carried.is_none());
    assert!(world.building(mill).is_some());
    assert!(
        world.economy.farm_production.is_empty(),
        "spent farm production must be released"
    );
    assert_eq!(
        world.issue_farm(PlayerId(0), second, farm),
        Err(EconomyError::UnknownEntity)
    );
}

#[test]
fn prepaid_reseeding_keeps_the_farmer_across_three_full_cycles_near_other_work() {
    let (mut world, farmer, mill, farm) = mill_and_farm();
    finish(&mut world, farm, 700);
    for _ in 0..3 {
        world.issue_farm_reseed(PlayerId(0), mill, true).unwrap();
    }
    let paid_wood = stock(&world).1;
    let house = world
        .insert_building(
            PlayerId(0),
            BuildingKind::House,
            aoe_core::TileRect::from_xywh(108, 104, 2, 2),
            false,
        )
        .unwrap();
    let mut cycles = 0;
    let mut rebuilding = false;
    for _ in 0..65_000 {
        world.advance();
        let b = world
            .building(farm)
            .expect("a prepaid farm must stay available");
        rebuilding |= !b.is_complete();
        if rebuilding && world.unit(farmer).unwrap().task == UnitTask::Farming {
            cycles += 1;
            rebuilding = false;
            assert_eq!(world.building(mill).unwrap().farm_reseeds, 3 - cycles);
            assert_eq!(stock(&world).0, 140 * u32::from(cycles));
            assert_eq!(stock(&world).1, paid_wood);
            assert_eq!(world.building(house).unwrap().work_done, 0);
            if cycles == 3 {
                return;
            }
        }
    }
    panic!(
        "reseeding stopped after {cycles} cycles: {:?}",
        world.unit(farmer)
    );
}

/// Economy-sleep oracle for a farmer: work waits on FARM production, then
/// a reseed rebuilds the farm under the same farmer.
#[test]
fn farming_sleep_on_and_off_agree_through_a_reseed() {
    let run = |sleep: bool| {
        let (mut world, _, mill, farm) = mill_and_farm();
        world.set_work_sleep(sleep);
        world.issue_farm_reseed(PlayerId(0), mill, true).unwrap();
        let slept = world.economy.tick_work.gather_slept;
        let hashes = (0..9_000)
            .map(|_| {
                world.advance();
                world.canonical_hash_hex()
            })
            .collect::<Vec<_>>();
        assert!(world.building(farm).is_some() || stock(&world).0 >= 140);
        (hashes, world.economy.tick_work.gather_slept - slept)
    };
    let (on, slept) = run(true);
    let (off, none) = run(false);
    assert_eq!(on, off);
    assert!(slept > 1_000 && none == 0, "slept {slept}, off {none}");
}

/// An armed enemy near the field: the cells an office would mark.
fn raid(world: &mut GameWorld) {
    let cells = (11..=14)
        .flat_map(|x| (11..=14).map(move |y| (x, y)))
        .collect::<Vec<_>>();
    world.economy.safety.restore(&[(PlayerId(0), cells)], &[]);
}

#[test]
fn a_prepaid_field_that_runs_empty_during_a_raid_is_sown_again() {
    let (mut world, worker, mill, farm) = mill_and_farm();
    finish(&mut world, farm, 700);
    world.issue_farm_reseed(PlayerId(0), mill, true).unwrap();
    world.building_mut(farm).unwrap().food_remaining = Some(1);
    let mut after_delivery = 0;
    for _ in 0..3000 {
        raid(&mut world);
        world.advance();
        assert!(world.building(farm).is_some(), "a prepaid field stays");
        after_delivery += u32::from(stock(&world).0 > 0);
        if after_delivery == 100 {
            break;
        }
    }
    assert_eq!(after_delivery, 100, "the last load was delivered");
    world.economy.safety.restore(&[], &[]);
    let farming = (0..3000).any(|_| {
        world.advance();
        world.building(farm).unwrap().is_complete()
            && world.unit(worker).unwrap().task == UnitTask::Farming
    });
    assert!(farming, "the same farmer works the field again");
    assert_eq!(world.building(mill).unwrap().farm_reseeds, 0);
}

#[test]
fn reserve_keeps_today_through_a_refund_a_reseed_and_a_save() {
    let (mut w, _, mill, _) = mill_and_farm();
    let p = PlayerId(0);
    w.issue_farm_reseed(p, mill, true).unwrap();
    let today = w.player_economy(p).unwrap().stockpile.amounts();
    w.issue_manager_reserve(p, None).unwrap();
    w.issue_farm_reseed(p, mill, false).unwrap();
    let (mut w, _) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, world());
    assert_eq!(w.player_economy(p).unwrap().manager_reserve(), today);
    let reseed = |w: &mut GameWorld| w.with_manager_funds(|w| w.issue_farm_reseed(p, mill, true));
    reseed(&mut w).unwrap();
    assert_eq!(reseed(&mut w), Err(EconomyError::InsufficientResources));
    let state = w.player_economy(p).unwrap();
    assert_eq!(state.stockpile.amounts(), today);
    assert_eq!(state.reserve_wait(w.tick().0), [false, true, false, false]);
    w.issue_farm_reseed(p, mill, true).unwrap();
    w.issue_manager_reserve(p, Some(10)).unwrap();
    assert_eq!(w.player_economy(p).unwrap().manager_reserve()[1], 100);
    reseed(&mut w).unwrap();
}
