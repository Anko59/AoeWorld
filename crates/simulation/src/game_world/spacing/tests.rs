use super::*;

#[test]
fn a_boxed_in_idle_unit_retries_on_its_next_phase_without_an_external_wake() {
    use aoe_core::{PlayerId, WorldConfig};
    let mut w = GameWorld::new(WorldConfig::default()).unwrap();
    let at = WorldPosition::from_tile_center(TileCoord::new(50, 50)).unwrap();
    let lower = w.spawn_villager(PlayerId(0), at).unwrap();
    let higher = w.spawn_villager(PlayerId(0), at).unwrap();
    assert!(lower < higher);
    for y in 49..=51 {
        for x in 49..=51 {
            w.economy.blocked_tiles.insert(TileCoord::new(x, y));
        }
    }
    w.tick.0 = u64::from(higher.0) % 4;
    let mut changed = Vec::new();
    w.advance_spacing(&mut changed);
    assert_eq!(w.idle_spacing.inspected_units, 1);
    assert!(changed.is_empty());
    assert_eq!(w.unit(higher).unwrap().position, at);
    // Alter only the test footprint. No movement or notification can
    // enrol this unit again between visits.
    for y in 49..=51 {
        for x in 49..=51 {
            w.economy.blocked_tiles.remove(&TileCoord::new(x, y));
        }
    }
    w.tick.0 += 4;
    w.advance_spacing(&mut changed);
    assert_eq!(changed, [higher]);
    assert_ne!(w.unit(higher).unwrap().position, at);
}
