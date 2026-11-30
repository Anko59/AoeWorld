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
use super::*;
use aoe_map::{MAP_SCHEMA_VERSION, MapPackage, MapRequest, Ratio};

/// A small synthetic package stored in a fresh directory, and its hash.
fn stored_package() -> (tempfile::TempDir, String) {
    let request = MapRequest {
        requested_side_meters: 1_000,
        compression: Ratio::new(1, 1).expect("ratio"),
        ..MapRequest::default()
    };
    let package = MapPackage::new(MAP_SCHEMA_VERSION, request, Vec::new()).expect("package");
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
