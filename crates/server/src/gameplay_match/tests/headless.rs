//! The headless match: `POST /match` without HTTP, a socket or a clock.
//!
//! The interface these tests pin, for the implementer:
//! - `HeadlessMatch::start(&HeadlessPlan)` loads the plan's package directory,
//!   builds a match of `seats` AI slots on the package named by `map_hash`
//!   (seed `seed`), with the same `launch` and `install` that `POST /match`
//!   runs, and seats every slot with the Rust AI.
//! - `HeadlessMatch::tick()` is one `GameplayService::tick`.
//! - `HeadlessMatch::order_log()` has one line per order the seats had applied
//!   when the plan says `record_orders`.
//! - With `human`, slot 0 is a scripted person: it subscribes and moves its
//!   camera by tick number, receives every message a browser would
//!   (`take_delivered`), and gives a few move orders (`human_orders`).
use super::*;
use aoe_map::{MAP_GENERATOR_VERSION, MapPackage, MapRequest, Ratio};

/// A small synthetic package stored in a fresh directory, and its hash.
fn stored_package() -> (tempfile::TempDir, String) {
    let request = MapRequest {
        requested_side_meters: 1_000,
        compression: Ratio::new(1, 1).expect("ratio"),
        ..MapRequest::default()
    };
    let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new()).expect("package");
    let directory = tempfile::tempdir().expect("directory");
    map_store::persist(Some(directory.path()), &package).expect("package stored");
    (directory, package.content_hash_hex())
}

fn plan(directory: &tempfile::TempDir, hash: &str, seed: u64) -> HeadlessPlan {
    HeadlessPlan {
        package_directory: directory.path().to_owned(),
        map_hash: hash.to_owned(),
        seats: 3,
        seed,
        late_game_percent: None,
        record_orders: true,
        human: false,
    }
}

/// The match at `seed`, ticked `ticks` times: its order log, world hash and tick.
async fn played(seed: u64, ticks: u32) -> (Vec<String>, [u8; 32], u64) {
    let (directory, hash) = stored_package();
    let game = HeadlessMatch::start(&plan(&directory, &hash, seed))
        .await
        .expect("a headless match on a stored package");
    for _ in 0..ticks {
        game.tick().await;
    }
    let (hash, tick) = game
        .gameplay()
        .inspect_scale_world(|world| (world.canonical_hash(), world.tick().0))
        .await;
    (game.order_log(), hash, tick)
}

#[tokio::test]
async fn every_slot_is_an_ai_seat_and_each_call_is_one_tick() {
    let (directory, hash) = stored_package();
    let game = HeadlessMatch::start(&plan(&directory, &hash, 7))
        .await
        .expect("a headless match");
    let slots = game.gameplay().slot_infos().await;
    assert_eq!(slots.len(), 3);
    assert!(slots.iter().all(|slot| !slot.human), "a slot is a person's");
    let before = game
        .gameplay()
        .inspect_scale_world(|world| world.tick().0)
        .await;
    for _ in 0..150 {
        game.tick().await;
    }
    let (after, units) = game
        .gameplay()
        .inspect_scale_world(|world| (world.tick().0, world.unit_count()))
        .await;
    assert_eq!(after, before + 150);
    assert!(units > 0);
    let log = game.order_log();
    assert!(!log.is_empty(), "the seats gave no orders");
    let seated: std::collections::BTreeSet<_> = log
        .iter()
        .filter_map(|line| line.split(' ').nth(1))
        .collect();
    assert!(seated.is_subset(&["0", "1", "2"].into()), "{seated:?}");
}

#[tokio::test]
async fn one_seed_gives_one_match_and_another_seed_another() {
    let first = played(7, 150).await;
    let second = played(7, 150).await;
    assert!(!first.0.is_empty());
    assert_eq!(first.0, second.0, "the order logs differ");
    assert_eq!(first.1, second.1, "the world hashes differ");
    let other = played(8, 150).await;
    assert_ne!(first.1, other.1, "the seed changed nothing");
}

#[tokio::test]
async fn a_package_that_is_not_in_the_directory_is_refused_by_name() {
    let (directory, _) = stored_package();
    let missing = "ab".repeat(32);
    let error = HeadlessMatch::start(&plan(&directory, &missing, 7))
        .await
        .err()
        .expect("a package that is not stored");
    assert!(error.to_string().contains(&missing), "{error}");
}

/// Units alive when the match has just started (no tick played).
async fn units_at_start(plan: &HeadlessPlan) -> usize {
    let game = HeadlessMatch::start(plan).await.expect("a headless match");
    game.gameplay()
        .inspect_scale_world(|world| world.unit_count())
        .await
}

#[tokio::test]
async fn the_late_game_recipe_seeds_every_village_before_the_first_tick() {
    let (directory, hash) = stored_package();
    let fresh = plan(&directory, &hash, 7);
    let late = HeadlessPlan {
        late_game_percent: Some(10),
        ..fresh.clone()
    };
    let (before, after) = (units_at_start(&fresh).await, units_at_start(&late).await);
    assert!(
        after > before + 30,
        "the recipe placed {} units over a fresh start of {before}",
        after - before.min(after)
    );
    let bigger = HeadlessPlan {
        late_game_percent: Some(20),
        ..fresh
    };
    assert!(
        units_at_start(&bigger).await > after,
        "the scale changed nothing"
    );
}

#[tokio::test]
async fn a_late_game_match_is_played_by_the_ai_and_stays_the_same_game() {
    let (directory, hash) = stored_package();
    let late = HeadlessPlan {
        late_game_percent: Some(10),
        ..plan(&directory, &hash, 7)
    };
    let mut hashes = Vec::new();
    for _ in 0..2 {
        let game = HeadlessMatch::start(&late)
            .await
            .expect("a late-game match");
        for _ in 0..60 {
            game.tick().await;
        }
        let hash = game
            .gameplay()
            .inspect_scale_world(|world| world.canonical_hash())
            .await;
        hashes.push((hash, game.order_log()));
    }
    assert_eq!(hashes[0], hashes[1], "one late-game seed played two games");
    assert!(!hashes[0].1.is_empty(), "the seats gave no orders");
}

#[tokio::test]
async fn a_bare_world_is_the_package_without_a_village_a_unit_or_a_seat() {
    let (directory, hash) = stored_package();
    let mut world = HeadlessMatch::bare_world(directory.path(), &hash)
        .await
        .expect("the world of a stored package");
    assert_eq!(world.unit_count(), 0, "a bare world holds no unit");
    assert_eq!(
        world.buildings().count(),
        0,
        "a bare world holds no building"
    );
    assert_eq!(world.tick().0, 0);
    for _ in 0..5 {
        world.advance();
    }
    assert_eq!(
        world.tick().0,
        5,
        "the caller ticks it, as the headless match does"
    );
    assert_eq!(world.unit_count(), 0, "nobody plays in it");
}

#[tokio::test]
async fn a_bare_world_of_a_package_that_is_not_stored_is_refused_by_name() {
    let (directory, _) = stored_package();
    let missing = "cd".repeat(32);
    let error = HeadlessMatch::bare_world(directory.path(), &missing)
        .await
        .expect_err("a package that is not stored");
    assert!(error.to_string().contains(&missing), "{error}");
}

/// A match of three seats whose first is the scripted person, ticked `ticks` times: the world
/// hash, what the person received, and the orders it gave.
async fn watched(ticks: u32) -> ([u8; 32], Delivered, u64) {
    let (directory, hash) = stored_package();
    let game = HeadlessMatch::start(&HeadlessPlan {
        human: true,
        ..plan(&directory, &hash, 7)
    })
    .await
    .expect("a headless match with a person");
    let mut delivered = Delivered::default();
    for _ in 0..ticks {
        game.tick().await;
        delivered.add(game.take_delivered().await);
    }
    let hash = game
        .gameplay()
        .inspect_scale_world(|world| world.canonical_hash())
        .await;
    (hash, delivered, game.human_orders().await)
}

#[tokio::test]
async fn a_human_plan_seats_one_person_and_ais_in_the_other_slots() {
    let (directory, hash) = stored_package();
    let game = HeadlessMatch::start(&HeadlessPlan {
        human: true,
        ..plan(&directory, &hash, 7)
    })
    .await
    .expect("a headless match with a person");
    let humans: Vec<bool> = game
        .gameplay()
        .slot_infos()
        .await
        .iter()
        .map(|slot| slot.human)
        .collect();
    assert_eq!(humans, [true, false, false]);
}

#[tokio::test]
async fn the_person_receives_frames_and_gives_orders_on_the_tick_and_twice_is_the_same() {
    let (hash, delivered, orders) = watched(320).await;
    assert!(delivered.messages > 320, "{delivered:?}");
    assert!(delivered.bytes > delivered.messages, "{delivered:?}");
    assert!(orders >= 1, "the person gave no order by tick 320");
    let again = watched(320).await;
    assert_eq!(
        (hash, delivered, orders),
        again,
        "the person changed between two runs"
    );
}

#[tokio::test]
async fn without_a_person_nothing_is_delivered_and_the_viewer_work_drains() {
    let (directory, hash) = stored_package();
    let game = HeadlessMatch::start(&plan(&directory, &hash, 7))
        .await
        .expect("a headless match");
    for _ in 0..20 {
        game.tick().await;
    }
    assert_eq!(game.take_delivered().await, Delivered::default());
    let _ = game.take_viewer_micros();
    assert_eq!(game.take_viewer_micros(), ViewerMicros::default());
}

#[tokio::test]
async fn a_match_laid_from_its_stage_list_seats_the_same_players_and_their_units() {
    let (directory, hash) = stored_package();
    let plan = HeadlessPlan {
        human: true,
        ..plan(&directory, &hash, 7)
    };
    let game = HeadlessMatch::start(&plan).await.expect("a headless match");
    for _ in 0..50 {
        game.tick().await;
    }
    let list = game
        .gameplay()
        .inspect_scale_world(|world| world.stage_list())
        .await;
    let (laid, applied) = HeadlessMatch::from_stage(&plan, &list)
        .await
        .expect("a match laid from the list");
    assert_eq!(applied.units_skipped, 0, "{applied:?}");
    assert_eq!(applied.units_placed, list.units.len());
    let humans: Vec<bool> = laid
        .gameplay()
        .slot_infos()
        .await
        .iter()
        .map(|slot| slot.human)
        .collect();
    assert_eq!(humans, [true, false, false]);
    let again = laid
        .gameplay()
        .inspect_scale_world(|world| world.stage_list())
        .await;
    let sorted = |units: &[aoe_simulation::StageUnit]| {
        let mut units: Vec<String> = units.iter().map(|unit| format!("{unit:?}")).collect();
        units.sort();
        units
    };
    assert_eq!(
        sorted(&again.units),
        sorted(&list.units),
        "the same units on the same tiles, in the seed's order"
    );
    // The plan's seed is the order the units are laid in: another seed, other ids, same units.
    let other = HeadlessPlan {
        seed: plan.seed + 1,
        ..plan.clone()
    };
    let (reordered, _) = HeadlessMatch::from_stage(&other, &list)
        .await
        .expect("laid at another seed");
    // The id each position got: `stage_list` sorts its units, ids show the laying order.
    let ids = |world: &aoe_simulation::GameWorld| {
        let mut ids: Vec<String> = world
            .units()
            .map(|unit| format!("{:?} {:?}", unit.position, unit.id))
            .collect();
        ids.sort();
        ids
    };
    let first = laid.gameplay().inspect_scale_world(ids).await;
    let second = reordered.gameplay().inspect_scale_world(ids).await;
    assert_ne!(first, second, "another seed, other ids");
    for _ in 0..20 {
        laid.tick().await;
    }
    assert!(laid.human_orders().await == 0, "no order before tick 300");
}

#[test]
fn a_seed_is_an_order_of_the_units_and_keeps_every_unit() {
    use crate::gameplay_match::headless::stage::in_seed_order;
    let list = aoe_simulation::StageList {
        version: 1,
        tick: 0,
        players: Vec::new(),
        buildings: Vec::new(),
        units: (0..40)
            .map(|x| aoe_simulation::StageUnit {
                player: aoe_core::PlayerId(1),
                kind: aoe_simulation::UnitKind::Villager,
                position: aoe_core::WorldPosition::new(x * 256, 0),
            })
            .collect(),
    };
    let one = in_seed_order(&list, 1);
    assert_eq!(
        one,
        in_seed_order(&list, 1),
        "a seed is always the same order"
    );
    assert_ne!(
        one.units,
        in_seed_order(&list, 2).units,
        "another seed, another order"
    );
    let mut kept = one.units.clone();
    kept.sort_by_key(|unit| unit.position.x);
    assert_eq!(kept, list.units, "every unit is kept");
}
