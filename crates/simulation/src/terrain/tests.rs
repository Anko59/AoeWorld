use super::*;
use aoe_core::Seed;

#[test]
fn reachable_tiles_stops_at_the_requested_bound() {
    let config = WorldConfig::new(64, 64, Seed(1)).expect("config");
    assert_eq!(
        Terrain::uniform(1).reachable_tiles(TileCoord::new(32, 32), config, 256),
        256
    );
}

#[test]
fn destination_feedback_uses_the_same_ground_and_occupancy_rule_as_movement() {
    for ground in [false, true] {
        for resource in [false, true] {
            for building in [false, true] {
                assert_eq!(
                    crate::destination_passable(ground, resource, building),
                    ground && !resource && !building
                );
            }
        }
    }
}
