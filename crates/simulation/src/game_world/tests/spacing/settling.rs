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
fn blocked_near_arrival_accepts_a_free_spot_and_stays_settled() {
    let mut w = world();
    let mover = w.spawn_villager(PlayerId(0), at(40, 30)).unwrap();
    w.spawn_villager(PlayerId(0), at(42, 30)).unwrap();
    w.issue_move(mover, at(42, 30)).unwrap();
    for _ in 0..160 {
        movement_tick(&mut w);
    }
    assert!(
        w.movement_order(mover).is_none(),
        "congested arrival never settled"
    );
    assert_eq!(w.units[w.lookup[&mover]].last_movement_error, None);
    assert_eq!(w.active_mover_count(), 0);
    let position = w.unit(mover).unwrap().position;
    assert!(distance(position, at(42, 30)) <= (3 * 1024_i64).pow(2));
    for _ in 0..80 {
        assert!(movement_tick(&mut w).is_empty());
        assert_eq!(w.unit(mover).unwrap().position, position);
    }
}

#[test]
fn boxed_far_order_retains_its_goal_without_a_false_static_failure() {
    let (mut w, mover) = boxed_mover_by(at(70, 30), PlayerId(1));
    for _ in 0..160 {
        movement_tick(&mut w);
    }
    assert!(w.movement_order(mover).is_some());
    assert_eq!(w.movement_failure(mover), None);
    // The smaller body has room to yield inside a sealed foreign ring, but
    // cannot pass through it or misreport the original goal as unreachable.
    assert!(distance(w.unit(mover).unwrap().position, at(40, 30)) <= 640_i64.pow(2));
    assert_eq!(w.movement_order(mover).unwrap().destination, at(70, 30));
}

#[test]
fn a_permanently_boxed_in_mover_gives_up_and_goes_idle() {
    use crate::game_world::movement_step::settling::GIVE_UP_AFTER_TICKS;
    // A sealed ring of another player's bodies cannot be squeezed through.
    let (mut w, mover) = boxed_mover_by(at(70, 30), PlayerId(1));
    for _ in 0..GIVE_UP_AFTER_TICKS / 2 {
        movement_tick(&mut w);
    }
    assert!(w.movement_order(mover).is_some(), "still within the wait");
    for _ in 0..4 * u32::from(GIVE_UP_AFTER_TICKS) {
        movement_tick(&mut w);
    }
    assert!(w.movement_order(mover).is_none(), "gave up");
    assert_eq!(w.movement_failure(mover), Some(GameWorldError::Unreachable));
    assert_eq!(w.active_mover_count(), 0);
    assert_eq!(w.unit(mover).unwrap().task, UnitTask::Idle);
    assert!(!w.unit(mover).unwrap().moving);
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
fn the_original_order_resumes_as_soon_as_temporary_traffic_clears() {
    let (mut w, mover) = boxed_mover(at(70, 30));
    for _ in 0..160 {
        movement_tick(&mut w);
    }
    assert_eq!(w.movement_failure(mover), None);
    let others = w
        .units()
        .filter(|u| u.id != mover)
        .map(|u| u.id)
        .collect::<Vec<_>>();
    for id in others {
        w.remove_unit(id);
    }
    assert!(w.movement_order(mover).is_some());
    for _ in 0..1200 {
        movement_tick(&mut w);
    }
    assert_eq!(w.unit(mover).unwrap().position, at(70, 30));
    assert!(w.movement_order(mover).is_none());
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
