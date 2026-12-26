//! Rust AI seats played inside the server (`AOE_AI_RUNTIME=rust`).
//!
//! The interface these tests pin, for the implementer:
//! - `crate::config::AiRuntime { Python, Rust }` (`Debug`, `PartialEq`, `Copy`)
//!   and `Config::ai_runtime_from(Option<&str>) -> Result<AiRuntime, String>`,
//!   the parser behind `Config::ai_runtime_from_env`; unset means `Rust`.
//! - `GameplayService::ai_order_log() -> Vec<AppliedOrder>` lists every order
//!   an in-process seat had applied, in application order, with the tick it
//!   was applied on (`tick: u64`) and its seat (`player: PlayerId`); the type
//!   is `Clone + Debug + PartialEq`.
//! - `aoe_simulation::OrderIssuer::RustAi` labels those orders.
use super::super::ai_seats::SteppedSeats;
use super::*;
use crate::config::AiRuntime;
use aoe_map::{MAP_GENERATOR_VERSION, MapPackage, MapRequest, Ratio};
use aoe_simulation::{BuildingKind, OrderIssuer, UnitKind};

/// Slot 0 is the person (never played in process); slots 1 and 2 are AI.
const SEATS: [bool; 3] = [true, false, false];

pub(crate) async fn match_state(seed: u64) -> AppState {
    match_state_with_rules(MatchRules::default().with_seed(seed)).await
}

fn empty_state() -> AppState {
    let config = crate::Config {
        bind: "127.0.0.1:0".parse().expect("address"),
        scenario: aoe_scenario::SMOKE,
        tick_hz: 20,
        asset_pack: None,
        map_package_directory: None,
        open_map_package: None,
        map_worker: None,
        geodata_cache_directory: ".cache/geodata".into(),
    };
    AppState::new(&config, "ai-seats-test").expect("state")
}

pub(crate) async fn match_state_with_rules(rules: MatchRules) -> AppState {
    let state = empty_state();
    let request = MapRequest {
        requested_side_meters: 1_000,
        compression: Ratio::new(1, 1).expect("ratio"),
        ..MapRequest::default()
    };
    let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new()).expect("package");
    let (service, _) = GameplayService::from_match_rules(
        package.clone(),
        None,
        &SEATS,
        &rules,
        &AtomicUsize::new(0),
        &|| false,
    )
    .expect("a small seeded match");
    state
        .map_packages
        .write()
        .await
        .insert(package.content_hash_hex(), package);
    *state.gameplay.write().await = service;
    state
}

#[test]
fn the_runtime_setting_names_rust_or_python_and_defaults_to_rust() {
    use crate::Config;
    assert_eq!(Config::ai_runtime_from(None), Ok(AiRuntime::Rust));
    assert_eq!(Config::ai_runtime_from(Some("")), Ok(AiRuntime::Rust));
    assert_eq!(AiRuntime::default(), AiRuntime::Rust);
    assert_eq!(
        Config::ai_runtime_from(Some("python")),
        Ok(AiRuntime::Python)
    );
    assert_eq!(Config::ai_runtime_from(Some("rust")), Ok(AiRuntime::Rust));
    assert!(Config::ai_runtime_from(Some("lua")).is_err());
}

#[tokio::test]
async fn with_the_python_runtime_no_seat_is_played_in_process() {
    let state = match_state(7).await;
    let seated = crate::gameplay_match::play_ai_seats(&state, AiRuntime::Python).await;
    assert_eq!(seated, 0);
    let gameplay = state.gameplay.read().await.clone();
    gameplay.tick().await;
    assert!(gameplay.ai_order_log().is_empty());
    let world = gameplay.world.read().await;
    assert_eq!(
        world.order_demand()[OrderIssuer::RustAi as usize].decisions,
        0
    );
}

#[tokio::test]
async fn the_rust_ai_gathers_and_trains_villagers_inside_the_server() {
    let state = match_state(21).await;
    let gameplay = state.gameplay.read().await.clone();
    let mut seats = SteppedSeats::new(&state, &gameplay).await;
    assert_eq!(seats.len(), 2, "both AI slots, not the person's");
    let ai = aoe_core::PlayerId(1);
    let mut trained = false;
    for _ in 0..400 {
        seats.before_tick(&gameplay).await.unwrap();
        gameplay.tick().await;
        let world = gameplay.world.read().await;
        trained |= world.buildings().any(|building| {
            building.player == ai
                && building.kind == BuildingKind::TownCenter
                && building.queued_units().next().is_some()
        });
    }
    let world = gameplay.world.read().await;
    let gatherers = world
        .units()
        .filter(|unit| unit.player == ai && unit.kind == UnitKind::Villager)
        .filter(|unit| world.gathering_kind(unit.id).is_some())
        .count();
    assert!(gatherers > 0, "no villager of the Rust AI is gathering");
    assert!(trained, "the Town Center never trained a villager");
    assert!(world.order_demand()[OrderIssuer::RustAi as usize].decisions > 0);
    assert_eq!(
        world.order_demand()[OrderIssuer::PythonAi as usize].decisions,
        0,
        "in-process orders are not Python's"
    );
    let log = gameplay.ai_order_log();
    assert!(!log.is_empty());
    assert!(
        log.iter()
            .all(|order| order.player != aoe_core::PlayerId(0)),
        "the person's seat is never played"
    );
}

#[tokio::test]
async fn the_headless_driver_provides_repeatable_orders_and_world_hashes() {
    async fn outcome() -> (Vec<crate::gameplay_match::AppliedOrder>, [u8; 32]) {
        let state = match_state(7).await;
        let gameplay = state.gameplay.read().await.clone();
        let mut seats = SteppedSeats::new(&state, &gameplay).await;
        for _ in 0..300 {
            seats.before_tick(&gameplay).await.unwrap();
            gameplay.tick().await;
        }
        let hash = gameplay.world.read().await.canonical_hash();
        (gameplay.ai_order_log(), hash)
    }
    let first = outcome().await;
    assert!(!first.0.is_empty(), "the seats gave no orders");
    assert_eq!(first, outcome().await);
}

/// Lets the jobs holding the preparation lanes finish, also when a test fails.
struct Release(std::sync::Arc<std::sync::atomic::AtomicBool>);

impl Drop for Release {
    fn drop(&mut self) {
        self.0.store(true, std::sync::atomic::Ordering::Release);
    }
}

/// Fills every background admission slot with a job that waits for `release`
/// (more jobs than the 64 slots: the surplus is refused at once).
async fn fill_preparation(gameplay: &GameplayService) -> Release {
    use std::sync::{Arc, atomic::AtomicBool, atomic::Ordering};
    let release = Release(Arc::new(AtomicBool::new(false)));
    for _ in 0..80 {
        let (gameplay, flag) = (gameplay.clone(), release.0.clone());
        tokio::spawn(async move {
            let _ = gameplay
                .prepare_terrain(false, move || {
                    while !flag.load(Ordering::Acquire) {
                        std::thread::sleep(std::time::Duration::from_millis(1));
                    }
                })
                .await;
        });
    }
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    release
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_seats_chunk_waits_in_the_queue_when_the_preparation_lanes_are_full() {
    let state = match_state(7).await;
    let gameplay = state.gameplay.read().await.clone();
    let hash = state
        .map_packages
        .read()
        .await
        .keys()
        .next()
        .cloned()
        .expect("the match's map package");
    let key = crate::terrain_cache::Key {
        content_hash: hash,
        x: 0,
        y: 0,
    };
    let release = fill_preparation(&gameplay).await;
    assert_eq!(
        crate::maps::terrain_chunk(&state, key.clone(), false).await,
        Err(axum::http::StatusCode::SERVICE_UNAVAILABLE),
        "the chunk route still refuses a full queue"
    );
    let source = crate::maps::SeatTerrain::new(&state, &gameplay).await;
    let browser_usage = state.terrain_cache.lock().await.usage();
    let queued = tokio::spawn({
        let source = source.clone();
        let (game, key) = (gameplay.clone(), key.clone());
        async move { source.queued(&game, key).await }
    });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(
        !queued.is_finished(),
        "a seat's chunk waits for its turn: neither refused nor spinning to a verdict"
    );
    release.0.store(true, std::sync::atomic::Ordering::Release);
    let chunk = tokio::time::timeout(std::time::Duration::from_secs(30), queued)
        .await
        .expect("the queued load completes in bounded time once the lanes drain")
        .expect("the load task")
        .expect("a chunk, not a refusal");
    assert_eq!(
        state.terrain_cache.lock().await.usage(),
        browser_usage,
        "native seats do not populate the browser terrain cache"
    );
    let terrain_bytes = || gameplay.ai_seats.mirror_storage().1;
    let first = terrain_bytes();
    assert!(first >= chunk.storage_bytes() + key.content_hash.len());
    let again = source.queued(&gameplay, key.clone()).await.unwrap();
    assert_eq!(terrain_bytes(), first, "another reader shares the catalog");
    let other = crate::maps::SeatTerrain::new(&state, &gameplay).await;
    assert_eq!(
        terrain_bytes(),
        first,
        "a seating retry leaves the live pool counted"
    );
    let second = other.queued(&gameplay, key.clone()).await.unwrap();
    assert_eq!(terrain_bytes(), 2 * first);
    drop(second);
    drop(other);
    assert_eq!(terrain_bytes(), first);
    assert!(std::sync::Arc::ptr_eq(&chunk, &again));
    let wire = crate::maps::terrain_chunk(&state, key, false)
        .await
        .unwrap();
    assert_eq!(
        *chunk,
        aoe_sdk::TerrainObservation::from_landscape(&wire.decode().unwrap()),
        "the same terrain and resources the SDK obtains over HTTP"
    );
}

#[path = "ai_seats/diplomacy.rs"]
mod diplomacy;

#[path = "ai_seats/relics.rs"]
mod relics;

#[path = "ai_seats/raid.rs"]
mod raid;

#[tokio::test]
async fn prepared_seats_read_public_ground_without_reopening_source_pages() {
    // The full page data lives in the generator. There is deliberately no
    // package directory for recomposing a second landscape from disk.
    let state = empty_state();
    let (package, pages) = flat::package(flat::FlatMap {
        tiles_per_side: 129,
        seed: 3,
    })
    .unwrap();
    let world =
        GameWorld::from_prepared_map(package.clone(), pages, vec![], vec![], vec![]).unwrap();
    let aoe_simulation::Terrain::Map { generator, .. } = world.terrain() else {
        panic!("map world");
    };
    let side = package.chunk_count_per_side() as i32;
    let chunks = (0..side)
        .flat_map(|y| (0..side).map(move |x| (x, y)))
        .map(|(x, y)| {
            generator
                .prepare_static_navigation_chunk(x, y, &|| false)
                .unwrap()
        })
        .collect();
    let generator = generator.clone();
    let scene = generator
        .landscape_chunk_with_cancel(0, 0, &|| false)
        .unwrap();
    let wire = aoe_map::CompactChunk::encode(&scene).unwrap();
    let game = GameplayService::from_world_slots(world, vec![], Some(package.content_hash), None);
    let key = crate::terrain_cache::Key {
        content_hash: package.content_hash_hex(),
        x: 0,
        y: 0,
    };
    state
        .map_packages
        .write()
        .await
        .insert(key.content_hash.clone(), package);
    let source = crate::maps::SeatTerrain::new(&state, &game).await;
    // The usual source path fails without pages, then the background bake arrives.
    assert_eq!(
        source.queued(&game, key.clone()).await,
        Err(axum::http::StatusCode::NOT_FOUND)
    );
    generator.install_static_navigation(chunks).unwrap();
    let observed = source.queued(&game, key.clone()).await.unwrap();
    assert_eq!(
        *observed,
        aoe_sdk::TerrainObservation::from_landscape(&wire.decode().unwrap())
    );
    // A different registered package with the same dimensions has no bake.
    let (foreign, _) = flat::package(flat::FlatMap {
        tiles_per_side: 129,
        seed: 4,
    })
    .unwrap();
    let other = crate::terrain_cache::Key {
        content_hash: foreign.content_hash_hex(),
        ..key.clone()
    };
    state
        .map_packages
        .write()
        .await
        .insert(other.content_hash.clone(), foreign);
    assert_eq!(
        source.queued(&game, other).await,
        Err(axum::http::StatusCode::NOT_FOUND)
    );
    let outside = crate::terrain_cache::Key { x: side, ..key };
    assert_eq!(
        source.queued(&game, outside).await,
        Err(axum::http::StatusCode::NOT_FOUND)
    );
}

#[path = "ai_seats/hierarchy.rs"]
mod hierarchy;
