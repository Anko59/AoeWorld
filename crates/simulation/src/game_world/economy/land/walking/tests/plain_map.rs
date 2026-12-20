//! The headless matches' map: a package with no elevation pages (#2413).
use super::*;
use aoe_map::{MAP_GENERATOR_VERSION, MapPackage, MapRequest, Ratio};

fn plain_world(seed: u64) -> GameWorld {
    let request = MapRequest {
        center_latitude_e7: 466_000_000,
        center_longitude_e7: 25_000_000,
        requested_side_meters: 128 * 2 * 30,
        compression: Ratio::new(30, 1).unwrap(),
        seed,
        ..MapRequest::default()
    };
    let package = MapPackage::new(MAP_GENERATOR_VERSION, request, Vec::new()).unwrap();
    GameWorld::from_map(package).unwrap()
}

/// Its relief once cut every Town Center into a pocket of about seventy tiles, so no Steward
/// could place a farm: the zone is the walking distance, and the ground had no way out.
#[test]
fn a_town_center_on_the_plain_map_owns_open_ground_well_past_its_doorstep() {
    for seed in 1..=3 {
        let mut world = plain_world(seed);
        let player = PlayerId(0);
        let office = EntityId(1000);
        let centre = TileCoord::new(64, 64);
        crate::game_world::tests::economy::fixture::survey(&mut world, player, centre, 60);
        let zone = install(
            &mut world,
            player,
            &[(office, TileRect::from_xywh(62, 62, 4, 4))],
        );
        let owned = (8..=40)
            .step_by(4)
            .filter(|d| zone.owns(office, TileCoord::new(centre.x + d, centre.y)))
            .count();
        assert!(owned >= 6, "seed {seed}: {owned} of 9 tiles east are owned");
    }
}
