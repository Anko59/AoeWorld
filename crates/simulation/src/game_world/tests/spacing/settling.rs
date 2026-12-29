//! Temporary congestion preserves orders and bounds work on every tick.
use super::*;

fn boxed_mover(destination: WorldPosition) -> (GameWorld, EntityId) {
    boxed_mover_by(destination, PlayerId(0))
}

fn boxed_mover_by(destination: WorldPosition, ring: PlayerId) -> (GameWorld, EntityId) {
    let mut w = world();
    w.set_fog_disabled(true);
    let mover = w.spawn_villager(PlayerId(0), at(40, 30)).unwrap();
    w.issue_move(mover, destination).unwrap();
    // A later crowd closes every escape edge without overlapping the mover.
    for (dx, dy) in [
        (-1, -1),
        (0, -1),
        (1, -1),
        (-1, 0),
        (1, 0),
        (-1, 1),
        (0, 1),
        (1, 1),
    ] {
        w.spawn_villager(
            ring,
            WorldPosition::new(at(40, 30).x + dx * 640, at(40, 30).y + dy * 640),
        )
        .unwrap();
    }
    (w, mover)
}

#[test]
fn a_briefly_blocked_mover_arrives_when_the_crowd_clears_before_the_give_up() {
    use crate::game_world::movement_step::settling::GIVE_UP_AFTER_TICKS;
    let (mut w, mover) = boxed_mover_by(at(70, 30), PlayerId(1));
    for _ in 0..GIVE_UP_AFTER_TICKS - 20 {
        movement_tick(&mut w);
    }
    assert!(w.movement_order(mover).is_some());
    assert_eq!(w.movement_failure(mover), None);
    let others = w
        .units()
        .filter(|u| u.id != mover)
        .map(|u| u.id)
        .collect::<Vec<_>>();
    for id in others {
        w.remove_unit(id);
    }
    for _ in 0..1200 {
        movement_tick(&mut w);
    }
    assert_eq!(w.unit(mover).unwrap().position, at(70, 30));
    assert!(w.movement_order(mover).is_none());
    assert_eq!(w.movement_failure(mover), None);
}

#[test]
fn sidestep_oscillation_cannot_replenish_the_obstruction_budget() {
    let (mut w, mover) = boxed_mover(at(70, 30));
    let index = w.lookup[&mover];
    let origin = w.unit(mover).unwrap().position;
    let hash = w.canonical_hash();
    w.record_unit_obstruction(index);
    assert_ne!(
        w.canonical_hash(),
        hash,
        "retry state affects future movement"
    );
    for n in 1..20 {
        w.tick.0 += 1;
        w.units[index].state.position.x = origin.x + if n % 2 == 0 { 256 } else { -256 };
        w.record_unit_obstruction(index);
        w.record_unit_obstruction(index); // one allowance per tick, including multi-segment steps
        w.observe_unit_progress(index);
        assert_eq!(w.units[index].obstruction.unwrap().blocked, n + 1);
    }
    w.units[index].state.position.x = origin.x + 640;
    w.observe_unit_progress(index);
    assert_eq!(w.units[index].obstruction.unwrap().blocked, 0);
    w.issue_stop(PlayerId(0), mover).unwrap();
    assert!(w.units[index].obstruction.is_none());
}
