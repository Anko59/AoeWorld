use super::*;
use aoe_core::{Formation, MAX_FORMATION_MEMBERS, PlayerId, TileCoord, WorldConfig};
use aoe_simulation::GameWorld;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn villagers() -> (GameWorld, Vec<EntityId>) {
    let mut world = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    world.set_fog_disabled(true);
    let ids = (0..MAX_FORMATION_MEMBERS as i32)
        .map(|i| {
            world
                .spawn_villager(PlayerId(0), at(16 + i % 64, 16 + i / 64))
                .unwrap()
        })
        .collect();
    (world, ids)
}

fn march(world: &mut GameWorld, ids: &[EntityId]) {
    let order = PendingAction::MoveSelection(SelectionMove {
        unit_ids: ids.to_vec(),
        formation: Formation::Line,
        destination: at(160, 160),
        queued: false,
        attack_move: false,
    });
    assert_eq!(apply(world, PlayerId(0), order), CommandResult::Accepted);
}

#[test]
fn full_scalar_selection_has_distinct_slots_and_one_marker() {
    let (mut world, ids) = villagers();
    march(&mut world, &ids);
    let slots: std::collections::BTreeSet<_> = ids
        .iter()
        .map(|&id| {
            assert_eq!(world.move_destinations(id), [at(160, 160)]);
            let p = world.movement_order(id).unwrap().destination;
            (p.x, p.y)
        })
        .collect();
    assert_eq!(slots.len(), ids.len());
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "requires PERFMON"]
fn scalar_selection_instructions() {
    let measure = |batch| {
        let (mut world, ids) = villagers();
        let mut counter = crate::gameplay::replay::counter::pinned().unwrap();
        if batch {
            march(&mut world, &ids);
        } else {
            for entity_id in ids {
                let action = PendingAction::Move {
                    entity_id,
                    destination: at(160, 160),
                    queued: false,
                    attack_move: false,
                };
                assert_eq!(
                    apply(&mut world, PlayerId(0), action),
                    CommandResult::Accepted
                );
            }
        }
        counter.disable().unwrap();
        let sample = counter.read_count_and_time().unwrap();
        assert_eq!(sample.time_enabled, sample.time_running);
        eprintln!("batch={batch} instructions={}", sample.count);
        sample.count
    };
    assert!(measure(true) < measure(false) / 2);
}
