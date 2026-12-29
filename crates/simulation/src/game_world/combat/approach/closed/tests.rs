use super::*;
use crate::UnitKind;
use aoe_core::{PlayerId, TileRect, WorldConfig};

fn fixture() -> (GameWorld, GameUnit, Goal) {
    let mut world = GameWorld::new(WorldConfig::default()).unwrap();
    world.set_fog_disabled(true);
    let from = WorldPosition::from_tile_center(TileCoord::new(100, 90)).unwrap();
    let id = world
        .spawn_kind(PlayerId(0), UnitKind::Militia, from)
        .unwrap();
    let unit = world.unit(id).unwrap();
    let goal = Goal::Building(TileRect::new(
        TileCoord::new(99, 99),
        TileCoord::new(102, 102),
    ));
    (world, unit, goal)
}

#[test]
fn the_proof_only_applies_on_the_closed_side_and_expires_with_the_pass() {
    let (mut world, unit, goal) = fixture();
    for x in 20..180 {
        world.economy.blocked_tiles.insert(TileCoord::new(x, 95));
    }
    let proof = world.closed_ground(unit, goal).unwrap();
    assert!(proof.covers(unit.position.tile_floor()));
    assert!(proof.covers(TileCoord::new(103, 87)));
    assert!(!proof.covers(TileCoord::new(103, 102)));
    assert!(!proof.covers(TileCoord::new(100, 20)));
    let full = world
        .attack_search_core(unit.id, &goal, &mut None, None)
        .unwrap();
    let shared = world
        .search_with_proof(unit.id, &goal, &mut None, None, true)
        .unwrap();
    assert_eq!(full.far, shared.far);
    assert_eq!(full.wait, shared.wait);
    assert_eq!(full.free_spot, shared.free_spot);
    assert_eq!(full.destination, shared.destination);
    world.economy.blocked_tiles.remove(&TileCoord::new(104, 95));
    assert!(world.closed_ground(unit, goal).is_none());
}

#[test]
fn an_exhausted_small_pocket_must_keep_its_individual_answer() {
    let (mut world, unit, goal) = fixture();
    for (dx, dy) in NEIGHBOURS {
        world
            .economy
            .blocked_tiles
            .insert(TileCoord::new(100 + dx, 90 + dy));
    }
    assert!(world.closed_ground(unit, goal).is_none());
}
