//! Farms: they need a mill, hold 140 food on 5x5 tiles, take one farmer and then vanish.
use super::{buildings::*, *};
mod contact;
mod group_builders;
mod unwatched;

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
fn a_farm_is_five_tiles_square_and_holds_140_food() {
    let rules = BuildingKind::Farm.rules();
    assert_eq!((rules.side, rules.depth, rules.food), (5, 5, 140));
    let mut world = world();
    let farm = completed_farm(&mut world);
    assert_eq!(world.building(farm).unwrap().food_remaining, Some(140));
    assert_eq!(world.building(farm).unwrap().footprint.width(), 5);
}

#[test]
fn farm_food_uses_the_building_rate_and_keeps_its_storage_limit() {
    use crate::civilisation::{CivilisationRules, GatherSource};

    for (factor, first_food) in [(10_000, 25), (10_500, 24), (11_500, 22)] {
        let mut world = world();
        world.set_tick_hz(10);
        let mut rules = CivilisationRules::new(1);
        rules.set_farm_production_factor(factor);
        rules.set_gather_source_multiplier(GatherSource::Farm, 15_000);
        world.set_civilisation_rules(PlayerId(0), rules).unwrap();
        let farm = completed_farm(&mut world);
        advance(&mut world, first_food - 1);
        assert_eq!(world.farm_food_ready(farm, 1), Some(0), "factor {factor}");
        world.advance();
        assert_eq!(world.farm_food_ready(farm, 1), Some(1), "factor {factor}");
        advance(&mut world, 1000);
        assert_eq!(world.farm_food_ready(farm, 1), Some(15), "factor {factor}");
        assert_eq!(world.building(farm).unwrap().food_remaining, Some(140));
    }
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

#[test]
fn a_snapshot_missing_farm_progress_rejects_before_restoring() {
    let mut saved = world();
    let farm = completed_farm(&mut saved);
    let mut snapshot = saved.snapshot([0; 32]).unwrap();
    assert!(snapshot.farm_progress.remove(&farm).is_some());

    let mut restored = world();
    assert!(matches!(
        restored.restore_snapshot(&snapshot, [0; 32], &|| false),
        Err(crate::SnapshotError::FarmProgress)
    ));
    assert_eq!(restored.buildings().count(), 0);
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
fn attacking_cancels_farming_and_removes_a_spent_farm() {
    let (mut world, worker, _, farm) = mill_and_farm();
    finish(&mut world, farm, 700);
    world.building_mut(farm).unwrap().food_remaining = Some(1);
    for _ in 0..2000 {
        if world.building(farm).unwrap().food_remaining == Some(0) {
            break;
        }
        world.advance();
    }
    assert_eq!(world.building(farm).unwrap().food_remaining, Some(0));
    let enemy = world
        .spawn_militia(PlayerId(1), world.unit(worker).unwrap().position)
        .unwrap();
    world.issue_attack(PlayerId(0), worker, enemy).unwrap();
    assert!(world.building(farm).is_none());
    assert_eq!(world.gathering_kind(worker), None);
    assert_eq!(
        world.unit(worker).unwrap().carried.map(|load| load.amount),
        Some(1)
    );
    assert_eq!(world.unit(worker).unwrap().task, UnitTask::Attacking);
}

#[test]
fn mill_reseed_queue_charges_refunds_and_validates_authority() {
    let (mut world, _, mill, farm) = mill_and_farm();
    let wood = stock(&world).1;
    assert_eq!(
        world.issue_farm_reseed(PlayerId(1), mill, true),
        Err(EconomyError::NotOwner)
    );
    assert_eq!(
        world.issue_farm_reseed(PlayerId(0), farm, true),
        Err(EconomyError::FarmUnavailable)
    );
    world.issue_farm_reseed(PlayerId(0), mill, true).unwrap();
    assert_eq!(world.building(mill).unwrap().farm_reseeds, 1);
    assert_eq!(stock(&world).1, wood - 60);
    world.issue_farm_reseed(PlayerId(0), mill, false).unwrap();
    assert_eq!(world.building(mill).unwrap().farm_reseeds, 0);
    assert_eq!(stock(&world).1, wood);
    assert!(world.issue_farm_reseed(PlayerId(0), mill, false).is_err());
    set_stock(&mut world, 0, 59, 0, 0);
    assert_eq!(
        world.issue_farm_reseed(PlayerId(0), mill, true),
        Err(EconomyError::InsufficientResources)
    );
}

/// Why builders stopped in long games but never in short tests (#2363): a farm
/// sown again was not on the list of unfinished sites, and finishing it took
/// the other sites near it off the list.
#[test]
fn a_builder_still_finds_the_next_foundation_after_a_farm_was_sown_again() {
    let (mut world, _, mill, farm) = mill_and_farm();
    finish(&mut world, farm, 700);
    let house = |world: &mut GameWorld, x| {
        let rect = aoe_core::TileRect::from_xywh(x, 110, 2, 2);
        world
            .insert_building(PlayerId(0), BuildingKind::House, rect, false)
            .unwrap()
    };
    let (first, next) = (house(&mut world, 110), house(&mut world, 113));
    world.issue_farm_reseed(PlayerId(0), mill, true).unwrap();
    world.building_mut(farm).unwrap().food_remaining = Some(1);
    let sown_again = (0..3000).any(|_| {
        world.advance();
        !world.building(farm).unwrap().is_complete()
    });
    assert!(sown_again);
    finish(&mut world, farm, 700);
    let builder = villager_at(&mut world, 109, 110);
    world
        .issue_construct(PlayerId(0), &[builder], first)
        .unwrap();
    finish(&mut world, first, 700);
    let job = world.economy.builders.get(&builder).map(|t| t.building);
    assert_eq!(job, Some(next));
}

#[test]
fn queued_reseed_rebuilds_once_and_keeps_the_same_farmer() {
    let (mut world, worker, mill, farm) = mill_and_farm();
    finish(&mut world, farm, 700);
    world.issue_farm_reseed(PlayerId(0), mill, true).unwrap();
    let wood = stock(&world).1;
    world.building_mut(farm).unwrap().food_remaining = Some(1);
    let mut rebuilding = false;
    for _ in 0..3000 {
        world.advance();
        let b = world
            .building(farm)
            .expect("queued reseed retains the farm");
        rebuilding |= !b.is_complete();
        if rebuilding && b.is_complete() && world.unit(worker).unwrap().task == UnitTask::Farming {
            assert_eq!(world.building(mill).unwrap().farm_reseeds, 0);
            assert_eq!(stock(&world).1, wood, "wood was paid when queued");
            assert_eq!(stock(&world).0, 1, "last load delivered before rebuilding");
            assert!(b.food_remaining.unwrap() > 125);
            return;
        }
    }
    panic!("same farmer must rebuild and resume without another order");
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

#[test]
fn reseeds_are_bounded_and_an_unfinished_mill_cannot_take_payment() {
    let (mut world, worker, mill, _) = mill_and_farm();
    set_stock(&mut world, 0, 10_000, 0, 0);
    for _ in 0..99 {
        world.issue_farm_reseed(PlayerId(0), mill, true).unwrap();
    }
    let before = world.canonical_hash();
    assert_eq!(
        world.issue_farm_reseed(PlayerId(0), mill, true),
        Err(EconomyError::Capacity)
    );
    assert_eq!(
        world.canonical_hash(),
        before,
        "full queue must not charge again"
    );
    fixture::survey(&mut world, PlayerId(0), at(112, 100), 4);
    let unfinished = world
        .issue_build(
            PlayerId(0),
            &[worker],
            BuildingKind::Mill,
            at(111, 99),
            false,
        )
        .unwrap();
    let before = stock(&world).1;
    assert_eq!(
        world.issue_farm_reseed(PlayerId(0), unfinished, true),
        Err(EconomyError::UnderConstruction)
    );
    assert_eq!(stock(&world).1, before);
}

#[test]
fn prepaid_reseed_counts_are_part_of_authoritative_replay_state() {
    let (mut world, _, mill, _) = mill_and_farm();
    let before = world.canonical_hash();
    // Isolate queue state from its wood payment: both must be replay inputs.
    world.building_mut(mill).unwrap().farm_reseeds = 1;
    assert_ne!(world.canonical_hash(), before);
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

#[test]
fn a_load_is_the_same_as_each_food_harvested_at_the_same_tick() {
    let mut batch = world();
    let mut pieces = world();
    batch.set_tick_hz(10);
    pieces.set_tick_hz(10);
    let farm = completed_farm(&mut batch);
    assert_eq!(farm, completed_farm(&mut pieces));
    for elapsed in [
        17, 45, 24, 401, 42, 900, 23, 1000, 910, 610, 705, 809, 688, 999, 540, 990, 1200, 999, 580,
    ] {
        advance(&mut batch, elapsed);
        advance(&mut pieces, elapsed);
        let got = batch.deplete_farm(farm, 15);
        let mut expected = None;
        for i in 1..=15 {
            let Some((taken, left)) = pieces.deplete_farm(farm, 1) else {
                break;
            };
            assert_eq!(taken, 1);
            expected = Some((i, left));
        }
        assert_eq!(got, expected);
        assert_eq!(batch.canonical_hash(), pieces.canonical_hash());
        assert_eq!(
            batch.farm_food_ready(farm, 1),
            pieces.farm_food_ready(farm, 1)
        );
    }
    assert_eq!(batch.building(farm).unwrap().food_remaining, Some(0));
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
fn a_field_finished_during_a_raid_is_worked_once_the_enemy_has_left() {
    let (mut world, worker, _, farm) = mill_and_farm();
    world.set_human_seats(&[PlayerId(0)]);
    for _ in 0..700 {
        raid(&mut world);
        world.advance();
        if world.building(farm).unwrap().is_complete() {
            break;
        }
    }
    assert!(world.building(farm).unwrap().is_complete());
    for _ in 0..100 {
        raid(&mut world);
        world.advance();
    }
    world.economy.safety.restore(&[], &[]);
    let farming = (0..2000).any(|_| {
        world.advance();
        world.economy.gatherers.contains_key(&worker)
    });
    assert!(farming, "its builder works the field after the raid");
}
