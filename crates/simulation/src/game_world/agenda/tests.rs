use super::*;

#[test]
fn a_wake_falls_due_once_and_a_reschedule_replaces_it() {
    let (a, b) = (EntityId(3), EntityId(7));
    let mut agenda = Agenda::default();
    agenda.schedule(Phase::Mover, b, 5);
    agenda.schedule(Phase::Mover, a, 5);
    agenda.schedule(Phase::Mover, a, 9);
    assert_eq!(agenda.pending(Phase::Mover), 2);
    let mut out = Vec::new();
    assert!(agenda.drain(Phase::Mover, 5, &mut out));
    assert_eq!(out, [b], "a's first wake was replaced");
    out.clear();
    assert!(agenda.drain(Phase::Mover, 9, &mut out));
    assert_eq!(out, [a]);
    assert_eq!(agenda.pending(Phase::Mover), 0);
}

#[test]
fn a_cancelled_wake_wakes_nobody() {
    let a = EntityId(1);
    let mut agenda = Agenda::default();
    agenda.schedule(Phase::Mover, a, 4);
    agenda.cancel(Phase::Mover, a);
    assert_eq!(agenda.due(Phase::Mover, a), None);
    assert_eq!(agenda.pending(Phase::Mover), 0);
    let mut out = Vec::new();
    assert!(!agenda.drain(Phase::Mover, 4, &mut out));
    assert!(out.is_empty());
}

#[test]
fn far_wakes_wait_in_the_overflow_and_a_late_first_drain_catches_up() {
    let (a, b, c) = (EntityId(1), EntityId(2), EntityId(3));
    let mut agenda = Agenda::default();
    // Scheduled from a restore far into the game: past the ring's reach.
    agenda.schedule(Phase::Mover, a, 127_000);
    agenda.schedule(Phase::Mover, b, 127_100);
    agenda.schedule(Phase::Mover, c, 127_000 + 3 * WHEEL);
    let mut out = Vec::new();
    assert!(agenda.drain(Phase::Mover, 127_000, &mut out));
    assert_eq!(out, [a]);
    out.clear();
    for tick in 127_001..=127_100 {
        agenda.drain(Phase::Mover, tick, &mut out);
    }
    assert_eq!(out, [b]);
    out.clear();
    for tick in 127_101..=127_000 + 3 * WHEEL {
        agenda.drain(Phase::Mover, tick, &mut out);
    }
    assert_eq!(out, [c], "an overflow wake reaches the ring in time");
}

#[test]
fn a_wake_in_the_past_falls_due_at_the_next_drain() {
    let a = EntityId(4);
    let mut agenda = Agenda::default();
    let mut out = Vec::new();
    agenda.drain(Phase::Mover, 50, &mut out);
    agenda.schedule(Phase::Mover, a, 10);
    assert_eq!(agenda.due(Phase::Mover, a), Some(51));
    assert!(agenda.drain(Phase::Mover, 51, &mut out));
    assert_eq!(out, [a]);
}

#[test]
fn the_oracle_names_a_mover_with_no_wake_and_a_wake_in_the_past() {
    use aoe_core::{PlayerId, Seed, WorldConfig, WorldPosition};
    let mut w = crate::GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    let at = |x: i32| WorldPosition::new(x * 1024, 30 * 1024);
    let [awake, lost, late] = [30, 40, 50].map(|x| {
        let id = w.spawn_militia(PlayerId(0), at(x)).unwrap();
        w.issue_move(id, at(x + 100)).unwrap();
        id
    });
    assert!(w.wake_oracle().is_empty(), "a fresh order is awake");
    w.tick = aoe_core::Tick(100);
    // `lost` has an order, but nothing will ever visit it again.
    w.active_movers.remove(lost);
    // `late` sleeps on a wake that fell due 95 ticks ago and was never drained.
    w.active_movers.remove(late);
    w.agenda.schedule(Phase::Mover, late, 5);
    let named: Vec<EntityId> = w.wake_oracle().into_iter().map(|(id, _)| id).collect();
    assert_eq!(named, [lost, late]);
    assert!(!named.contains(&awake));
    let reasons: Vec<&str> = w.wake_oracle().into_iter().map(|(_, why)| why).collect();
    assert_ne!(reasons[0], reasons[1], "each fault is named for what it is");
}
