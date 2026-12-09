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
    assert_eq!(agenda.woken(Phase::Mover), 2);
}

#[test]
fn a_cancelled_wake_wakes_nobody_and_phases_are_apart() {
    let a = EntityId(1);
    let mut agenda = Agenda::default();
    agenda.schedule(Phase::Mover, a, 4);
    agenda.schedule(Phase::Group, a, 4);
    agenda.cancel(Phase::Mover, a);
    assert_eq!(agenda.due(Phase::Mover, a), None);
    assert_eq!(agenda.due(Phase::Group, a), Some(4));
    let mut out = Vec::new();
    assert!(!agenda.drain(Phase::Mover, 4, &mut out));
    assert!(agenda.drain(Phase::Group, 4, &mut out));
    assert_eq!(out, [a]);
}

#[test]
fn far_wakes_wait_in_the_overflow_and_a_late_first_drain_catches_up() {
    let (a, b, c) = (EntityId(1), EntityId(2), EntityId(3));
    let mut agenda = Agenda::default();
    // Scheduled from a restore far into the game: past the ring's reach.
    agenda.schedule(Phase::Group, a, 127_000);
    agenda.schedule(Phase::Group, b, 127_100);
    agenda.schedule(Phase::Group, c, 127_000 + 3 * WHEEL);
    let mut out = Vec::new();
    assert!(agenda.drain(Phase::Group, 127_000, &mut out));
    assert_eq!(out, [a]);
    out.clear();
    for tick in 127_001..=127_100 {
        agenda.drain(Phase::Group, tick, &mut out);
    }
    assert_eq!(out, [b]);
    out.clear();
    for tick in 127_101..=127_000 + 3 * WHEEL {
        agenda.drain(Phase::Group, tick, &mut out);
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
