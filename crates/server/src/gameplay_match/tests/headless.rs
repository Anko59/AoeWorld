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
        civilisations: None,
    }
}

#[tokio::test]
async fn frame_checks_include_content_and_ignore_new_session_credentials() {
    let (directory, hash) = stored_package();
    let start = HeadlessPlan {
        human: true,
        civilisations: None,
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
