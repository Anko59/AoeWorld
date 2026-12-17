//! The scale-measurement hooks: capacity limits, the tick probe and the wildlife skip.
use super::*;
use crate::{AnimalKind, EconomyError, WorldLimits};

mod capacity;
mod determinism;
mod passes;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn busy_world() -> GameWorld {
    let mut w = world();
    let a = w.spawn_unit(PlayerId(0), at(100, 100)).unwrap();
    let b = w.spawn_villager(PlayerId(1), at(110, 100)).unwrap();
    w.issue_move(a, at(130, 100)).unwrap();
    w.issue_move(b, at(110, 140)).unwrap();
    w.spawn_animal(AnimalKind::Deer, at(112, 101)).unwrap();
    w
}

#[test]
fn wildlife_counts_live_units_outside_sight_and_scores_across_a_cell_edge() {
    let mut w = world();
    let player = PlayerId(0);
    let visible = w.spawn_unit(player, at(104, 100)).unwrap();
    let distant = w.spawn_unit(PlayerId(1), at(113, 100)).unwrap();
    let dead = w.spawn_unit(PlayerId(1), at(105, 100)).unwrap();
    let dead_index = w.lookup[&dead];
    w.units[dead_index].state.hp = 0;
    w.kill_unit(dead_index);
    let sheep = w.spawn_animal(AnimalKind::Sheep, at(103, 100)).unwrap();

    let mut changed = Vec::new();
    w.advance_wildlife(&mut changed);
    assert!(w.unit(visible).is_some());
    assert_eq!(w.animal(sheep).unwrap().owner, Some(player));
    assert_eq!(w.wildlife_stats().candidate_pairs, 1);

    let other = w.spawn_animal(AnimalKind::Sheep, at(111, 100)).unwrap();
    w.advance_wildlife(&mut changed);
    assert!(w.unit(distant).is_some());
    assert_eq!(w.animal(other).unwrap().owner, Some(PlayerId(1)));
    // The first sheep is now owned and sleeps through the second spawn.
    assert_eq!(w.wildlife_stats().candidate_pairs, 2);
}

#[test]
fn route_timing_observer_balances_polls_without_changing_replay() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    #[derive(Debug, Default)]
    struct Probe(AtomicUsize, AtomicUsize);
    impl crate::PlanningProbe for Probe {
        fn begin(&self) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
        fn end(&self) {
            self.1.fetch_add(1, Ordering::Relaxed);
        }
    }
    let probe = Arc::new(Probe::default());
    let mut plain = busy_world();
    let mut observed = busy_world();
    plain
        .place_town_center(PlayerId(0), TileCoord::new(20, 20))
        .unwrap();
    observed
        .place_town_center(PlayerId(0), TileCoord::new(20, 20))
        .unwrap();
    observed.set_planning_probe(probe.clone());
    let id = observed.units().next().unwrap().id;
    plain.issue_move(id, at(130, 110)).unwrap();
    observed.issue_move(id, at(130, 110)).unwrap();
    for _ in 0..40 {
        assert_eq!(plain.advance(), observed.advance());
    }
    assert_eq!(plain.canonical_hash(), observed.canonical_hash());
    assert!(probe.0.load(Ordering::Relaxed) > 0);
    assert_eq!(
        probe.0.load(Ordering::Relaxed),
        probe.1.load(Ordering::Relaxed)
    );
}
