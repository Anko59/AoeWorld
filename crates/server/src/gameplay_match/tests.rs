use super::*;

use aoe_simulation::GameWorld;

#[path = "tests/ai_seats.rs"]
pub(crate) mod ai_seats;
#[path = "tests/headless.rs"]
mod headless;
#[path = "tests/measured_saves.rs"]
mod measured_saves;
#[path = "tests/private_files.rs"]
mod private_files;
#[path = "tests/real_package.rs"]
mod real_package;
#[path = "tests/route_quality.rs"]
mod route_quality;
#[test]
fn explicit_benchmark_starts_reject_count_bounds_and_overlap() {
    let (package, pages) = flat::package(flat::FlatMap {
        tiles_per_side: 300,
        seed: 3,
    })
    .unwrap();
    for starts in [
        vec![],
        vec![TileCoord::new(-1, 50), TileCoord::new(200, 200)],
        vec![TileCoord::new(60, 60), TileCoord::new(61, 61)],
    ] {
        let mut world =
            GameWorld::from_prepared_map(package.clone(), pages.clone(), vec![], vec![], vec![])
                .unwrap();
        assert!(
            super::seats::place_explicit(
                &mut world,
                2,
                &starts,
                &AtomicUsize::new(0),
                &|| false,
                &mut super::seats::default_rules
            )
            .is_err()
        );
    }
}
