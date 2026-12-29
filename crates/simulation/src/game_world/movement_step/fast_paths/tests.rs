use super::super::*;
use aoe_core::{Seed, WorldConfig};

#[test]
fn empty_cell_sweeps_match_full_geometry_at_fractional_boundaries() {
    use crate::UnitKind;
    for kind in [UnitKind::Scout, UnitKind::Mangonel] {
        let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(0)).unwrap()).unwrap();
        let from = WorldPosition::new(20 * 1024, 20 * 1024 + 1);
        let actor = world.spawn_kind(PlayerId(0), kind, from).unwrap();
        let other = world
            .spawn_kind(PlayerId(1), kind, WorldPosition::new(40000, 40000))
            .unwrap();
        let index = world.lookup[&actor];
        let mut proven = 0;
        for dx in [-2049, -1025, -1024, -513, -1, 0, 1, 513, 1024, 1025, 2049] {
            for dy in [-2049, -1025, -1024, -513, -1, 0, 1, 513, 1024, 1025, 2049] {
                let other_index = world.lookup[&other];
                let old = world.units[other_index].state.position;
                world.units[other_index].state.position =
                    WorldPosition::new(from.x + dx, from.y + dy);
                let state = world.units[other_index].state;
                world.track_unit_step(other, old.tile_floor(), &state);
                for to in [
                    WorldPosition::new(from.x + 100, from.y),
                    WorldPosition::new(from.x - 100, from.y + 99),
                ] {
                    let full = world.collision_sweep_full(index, from, to, false, false, None);
                    assert_eq!(world.collision_sweep(index, from, to, false, false), full);
                    if world.sweep_cells_clear(index, from, to, 0) {
                        proven += 1;
                        assert!(full, "{kind:?}, other offset ({dx}, {dy}), to {to:?}");
                    }
                }
            }
        }
        assert!(proven > 0);
    }
}

/// Called by every no-op hit in unit tests: execute the entire old apply and
/// prove its canonical state and output lists equal the skipped operation.
pub(super) fn assert_stationary_apply(world: &mut GameWorld, step: FastStep) {
    let stored = &world.units[step.index];
    let before = (
        stored.state,
        step.order,
        stored.bucket,
        stored.planning_since,
        stored.route.clone(),
    );
    let index = step.index;
    let id = step.state.id;
    let keeps_moving = step.keeps_moving;
    let mut still = Vec::new();
    let mut changed = Vec::new();
    assert!(world.apply_step_full(step, &mut still, &mut changed));
    let stored = &world.units[index];
    assert_eq!(
        (
            stored.state,
            stored.order,
            stored.bucket,
            stored.planning_since,
            stored.route.clone()
        ),
        before
    );
    assert!(stored.obstruction.is_none());
    assert_eq!(still, if keeps_moving { vec![id] } else { vec![] });
    assert!(changed.is_empty());
}

pub(super) fn assert_settling_skip(world: &mut GameWorld, index: usize) {
    let unit = &world.units[index];
    let before = (
        unit.state,
        unit.order,
        unit.bucket,
        unit.planning_since,
        unit.route.clone(),
    );
    assert!(!world.settle_obstructed_unit(index));
    let unit = &world.units[index];
    assert_eq!(
        (
            unit.state,
            unit.order,
            unit.bucket,
            unit.planning_since,
            unit.route.clone()
        ),
        before
    );
    assert!(unit.obstruction.is_none());
}
