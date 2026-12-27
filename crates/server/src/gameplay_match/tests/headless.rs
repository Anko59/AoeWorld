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
        game.tick().await.unwrap();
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
async fn watching_all_units_gives_the_staged_simulation_a_whole_map_view() {
    let (directory, hash) = stored_package();
    let game = HeadlessMatch::start(&HeadlessPlan {
        human: true,
        ..plan(&directory, &hash, 7)
    })
    .await
    .expect("a headless match with a person");
    game.watch_all_units().await;
    game.tick().await.unwrap();
    game.gameplay()
        .inspect_scale_world(|world| {
            let [view] = world.human_views() else {
                panic!("one scripted person must watch the map");
            };
            assert!(view.unit_zoom);
            assert_eq!(view.region.min, aoe_core::TileCoord::new(0, 0));
            assert_eq!(view.region.width(), world.config().width_tiles);
            assert_eq!(view.region.height(), world.config().height_tiles);
        })
        .await;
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
async fn frame_checks_include_content_and_ignore_new_session_credentials() {
    let (directory, hash) = stored_package();
    let start = HeadlessPlan {
        human: true,
        ..plan(&directory, &hash, 7)
    };
    let play = async || {
        let game = HeadlessMatch::start(&start).await.unwrap();
        let (welcome, empty) = game.take_checked_delivery().await.unwrap();
        assert_eq!(welcome.messages, 1);
        assert_eq!(
            game.take_checked_delivery().await.unwrap(),
            (Delivered::default(), empty)
        );
        game.tick().await.unwrap();
        let (sent, digest) = game.take_checked_delivery().await.unwrap();
        assert!(sent.bytes > 0);
        assert_ne!(digest, empty);
        assert_eq!(game.take_delivered().await, Delivered::default());
        (sent, digest)
    };
    assert_eq!(play().await, play().await);
}

#[tokio::test]
async fn the_census_writer_drains_exactly_the_scripted_frames_each_tick() {
    let (directory, hash) = stored_package();
    let start = HeadlessPlan {
        human: true,
        ..plan(&directory, &hash, 7)
    };
    let direct = HeadlessMatch::start(&start).await.unwrap();
    let writing = HeadlessMatch::start(&start).await.unwrap();
    assert!(
        writing.tick_with_writer().await.is_err(),
        "welcome is still queued"
    );
    direct.take_delivered().await;
    writing.take_delivered().await;
    for _ in 0..4 {
        direct.tick().await.unwrap();
        let frames = direct.take_checked_delivery().await.unwrap();
        assert_eq!(frames, writing.tick_with_writer().await.unwrap());
        assert_eq!(writing.take_delivered().await, Delivered::default());
    }
}

#[tokio::test]
async fn without_a_person_nothing_is_delivered_and_the_viewer_work_drains() {
    let (directory, hash) = stored_package();
    let game = HeadlessMatch::start(&plan(&directory, &hash, 7))
        .await
        .expect("a headless match");
    for _ in 0..20 {
        game.tick().await.unwrap();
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
        game.tick().await.unwrap();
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
    // A Steward seated in a Town Center is not a unit in the list, and the match laid from it
    // starts its AI seats with the start-kit Steward again (#1976): compare the other units.
    let sorted = |units: &[aoe_simulation::StageUnit]| {
        let mut units: Vec<String> = units
            .iter()
            .filter(|unit| unit.kind != aoe_simulation::UnitKind::Steward)
            .map(|unit| format!("{unit:?}"))
            .collect();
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
        laid.tick().await.unwrap();
    }
    assert!(laid.human_orders().await == 0, "no order before tick 300");
}

#[test]
fn a_seed_is_an_order_of_the_units_and_keeps_every_unit() {
    use crate::gameplay_match::headless::stage::in_seed_order;
    let list = aoe_simulation::StageList {
        version: 1,
        tick: 0,
        resources: None,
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

#[tokio::test]
async fn every_town_gets_scouts_that_explore_on_their_own() {
    let (directory, hash) = stored_package();
    let game = HeadlessMatch::start(&HeadlessPlan {
        late_game_percent: Some(10),
        ..plan(&directory, &hash, 7)
    })
    .await
    .expect("a headless match");
    assert_eq!(game.gameplay().send_scouts(4).await, 3 * 4);
    for _ in 0..20 {
        game.tick().await.unwrap();
    }
    let (exploring, regions) = game
        .gameplay()
        .inspect_scale_world(|world| {
            let counters = world.counters();
            (
                world.units().filter(|unit| unit.auto_scout).count(),
                counters["scout_regions"],
            )
        })
        .await;
    assert!(exploring >= 12, "{exploring} scouts explore");
    // The towns of this small map stand in closed pockets, so few can ride;
    // but in each town they looked for a way.
    assert!(regions >= 3, "{regions} regions read");
}
