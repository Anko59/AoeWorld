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

#[test]
fn the_oracle_names_a_carrier_with_no_wake_and_one_that_sleeps_past_its_group() {
    use aoe_core::{Formation, PlayerId, Seed, WorldConfig, WorldPosition};
    let mut w = crate::GameWorld::new(WorldConfig::new(256, 256, Seed(1)).unwrap()).unwrap();
    w.set_human_seats(&[PlayerId(0)]);
    let tile = |x: i32, y: i32| WorldPosition::new(x * 1024, y * 1024);
    let army: Vec<_> = (0..3)
        .map(|n| {
            w.spawn_kind(PlayerId(1), crate::UnitKind::Militia, tile(60, 100 + n))
                .unwrap()
        })
        .collect();
    w.issue_formation_move(
        PlayerId(1),
        &army,
        Formation::Line,
        tile(200, 101),
        false,
        false,
    )
    .unwrap();
    let leader = w.units[w.lookup[&army[1]]].formation.unwrap();
    assert!(w.wake_oracle().is_empty(), "a fresh order is awake");
    // Awake carrier, then one nothing will step again.
    w.active_movers.remove(leader);
    w.agenda.cancel(Phase::Mover, leader);
    let why = |w: &crate::GameWorld| -> Vec<&str> {
        w.wake_oracle()
            .into_iter()
            .filter(|f| f.0 == leader)
            .map(|f| f.1)
            .collect()
    };
    assert_eq!(why(&w), ["its carrier has no wake"]);
    // A wake that fell due long ago.
    w.tick = aoe_core::Tick(100);
    w.agenda.schedule(Phase::Mover, leader, 5);
    assert_eq!(why(&w), ["its carrier's wake is in the past"]);
    // Woken on time, it is clean.
    w.agenda.schedule(Phase::Mover, leader, 150);
    assert_eq!(why(&w), Vec::<&str>::new());
    // The group rides and dozes until its turn; the carrier sleeps past it.
    for _ in 0..600 {
        if w.group_dozes_riding(leader) {
            break;
        }
        w.advance();
    }
    assert!(w.group_dozes_riding(leader), "the group never rode");
    let group_wake = w.agenda.due(Phase::Group, leader).unwrap();
    w.active_movers.remove(leader);
    w.agenda.schedule(Phase::Mover, leader, group_wake + 5);
    assert_eq!(why(&w), ["its carrier sleeps past its group"]);
    w.agenda.schedule(Phase::Mover, leader, group_wake);
    assert_eq!(why(&w), Vec::<&str>::new());
}

#[test]
fn replacing_deadlines_matches_an_ordered_table_across_ring_wraps_and_late_drains() {
    let mut agenda = Agenda::default();
    let phase = Phase::Mover;
    let mut table = BTreeMap::new();
    let mut tick = 0u64;
    let mut state = 0x3e27_5416_ae90_52c1u64;
    assert_eq!(agenda.storage_bytes(), 0);
    for step in 0u64..400 {
        for _ in 0..23 {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let id = EntityId(((state >> 24) % 79) as u32);
            if state.is_multiple_of(4) {
                agenda.cancel(phase, id);
                table.remove(&id);
            } else {
                let due = tick + ((state >> 37) % (3 * WHEEL));
                table.insert(id, due);
                agenda.schedule(phase, id, due);
                agenda.schedule(phase, id, due);
            }
        }
        let through = tick
            + if step.is_multiple_of(19) {
                WHEEL + 21
            } else {
                step % 7
            };
        let mut actual = Vec::new();
        let mut expected = Vec::new();
        table.retain(|&id, due| {
            if *due <= through {
                expected.push(id);
            }
            *due > through
        });
        assert_eq!(
            agenda.drain(phase, through, &mut actual),
            !expected.is_empty()
        );
        assert_eq!(actual, expected);
        assert_eq!(agenda.pending(phase), table.len());
        tick = through + 1;
    }
    assert!(agenda.storage_bytes() > 0);
}
