//! Integrated traffic regressions: every actor must progress, not just the leader.
use super::*;
use crate::{BuildingKind, UnitKind, UnitTask};

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn distance(a: WorldPosition, b: WorldPosition) -> i64 {
    let x = i64::from(a.x) - i64::from(b.x);
    let y = i64::from(a.y) - i64::from(b.y);
    x * x + y * y
}

#[test]
fn small_units_can_arrive_at_separate_positions_in_the_same_tile() {
    let mut w = world();
    let a = w
        .spawn_villager(
            PlayerId(0),
            WorldPosition::new(30 * 1024 + 220, 30 * 1024 + 220),
        )
        .unwrap();
    let b = w
        .spawn_villager(
            PlayerId(0),
            WorldPosition::new(30 * 1024 + 800, 30 * 1024 + 800),
        )
        .unwrap();
    assert!(w.arrival_position_free(w.lookup[&a]));
    assert!(w.arrival_position_free(w.lookup[&b]));
    let before = [w.unit(a).unwrap().position, w.unit(b).unwrap().position];
    for _ in 0..100 {
        w.advance();
    }
    assert_eq!(
        [w.unit(a).unwrap().position, w.unit(b).unwrap().position],
        before
    );
}

fn attacking_army(kind: UnitKind, count: i32) -> (GameWorld, EntityId, Vec<EntityId>) {
    let mut w = world();
    w.set_fog_disabled(true);
    w.place_town_center(PlayerId(1), TileCoord::new(90, 90))
        .unwrap();
    let house = w
        .insert_building(
            PlayerId(1),
            BuildingKind::House,
            TileRect::from_xywh(60, 60, 2, 2),
            true,
        )
        .unwrap();
    // Keep the target alive long enough to observe every attacker's first strike.
    w.building_mut(house).unwrap().hp = 20_000;
    let ids = (0..count)
        .map(|i| {
            w.spawn_kind(PlayerId(0), kind, at(50 - i / 4, 59 + i % 4))
                .unwrap()
        })
        .collect::<Vec<_>>();
    for &id in &ids {
        w.issue_attack(PlayerId(0), id, house).unwrap();
    }
    (w, house, ids)
}

#[test]
fn eight_archers_stop_at_range_and_fire_without_crowding_the_house() {
    let (mut w, _, ids) = attacking_army(UnitKind::Archer, 8);
    let mut fired = BTreeSet::new();
    let mut stalled = vec![0; ids.len()];
    let mut previous = ids
        .iter()
        .map(|&id| w.unit(id).unwrap().position)
        .collect::<Vec<_>>();
    for tick in 0..700 {
        w.advance();
        for (n, &id) in ids.iter().enumerate() {
            let unit = w.unit(id).unwrap();
            if w.weapon_ready_tick(w.lookup[&id]) > w.tick().0 {
                fired.insert(id);
            }
            if fired.contains(&id) {
                assert_eq!(unit.task, UnitTask::Attacking);
                assert!(!unit.moving);
                let goal = w
                    .attack_goal(unit.attack_target.unwrap(), PlayerId(0))
                    .unwrap();
                let range = crate::game_world::navy::attack_range(&w.unit_stats(id).unwrap());
                assert!(goal.distance_squared(unit.position) <= range * range);
                assert!(goal.distance_squared(unit.position) >= 3 * 1024 * 3 * 1024);
            }
            if unit.position != previous[n] || fired.contains(&id) {
                stalled[n] = 0;
            } else {
                stalled[n] += 1;
            }
            assert!(stalled[n] <= 160, "{id:?} stalled at {tick}");
            previous[n] = unit.position;
        }
    }
    assert_eq!(fired.len(), ids.len());
}

#[path = "aoe2_model/gathering.rs"]
mod gathering;

#[test]
fn a_large_nearby_population_cannot_hide_the_actual_blocker() {
    let mut w = world();
    w.set_fog_disabled(true);
    let actor = w.spawn_villager(PlayerId(0), at(33, 33)).unwrap();
    for _ in 0..128 {
        w.spawn_villager(PlayerId(0), at(38, 38)).unwrap();
    }
    w.spawn_villager(
        PlayerId(0),
        WorldPosition::new(at(33, 33).x + 200, at(33, 33).y),
    )
    .unwrap();
    assert!(w.local_position_occupied(w.lookup[&actor], w.unit(actor).unwrap().position));
}

#[test]
fn every_attacker_of_a_burst_searches_at_most_once_a_tick_and_moves() {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    #[derive(Debug, Default)]
    struct Searches(AtomicUsize);
    impl crate::PlanningProbe for Searches {
        fn begin(&self) {}
        fn end(&self) {}
        fn movement_span(&self, name: &'static str) -> Option<Box<dyn aoe_map::NavigationSpan>> {
            if name == "attack_position_search" {
                self.0.fetch_add(1, Ordering::Relaxed);
            }
            None
        }
    }
    let mut w = world();
    w.set_fog_disabled(true);
    let probe = Arc::new(Searches::default());
    w.set_planning_probe(probe.clone());
    let target = w
        .place_town_center(PlayerId(1), TileCoord::new(210, 180))
        .unwrap();
    let ids = (0..12)
        .map(|n| w.spawn_militia(PlayerId(0), at(30, 30 + n)).unwrap())
        .collect::<Vec<_>>();
    for &id in &ids {
        w.issue_attack(PlayerId(0), id, target).unwrap();
    }
    assert!((1..=ids.len()).contains(&probe.0.load(Ordering::Relaxed)));
    let starts = ids
        .iter()
        .map(|&id| w.unit(id).unwrap().position)
        .collect::<Vec<_>>();
    for tick in 0..150 {
        probe.0.store(0, Ordering::Relaxed);
        w.advance();
        assert!(
            probe.0.load(Ordering::Relaxed) <= ids.len(),
            "attack search burst at {tick}"
        );
        assert!(
            ids.iter()
                .all(|&id| w.unit(id).unwrap().attack_target == Some(target))
        );
    }
    for (&id, before) in ids.iter().zip(starts) {
        assert_ne!(
            w.unit(id).unwrap().position,
            before,
            "attacker {id:?} never moved"
        );
    }
}

#[test]
fn a_shared_click_at_the_map_edge_keeps_legal_connected_arrivals() {
    let mut w = world();
    let a = w.spawn_villager(PlayerId(0), at(5, 5)).unwrap();
    let b = w.spawn_villager(PlayerId(0), at(6, 5)).unwrap();
    for id in [a, b] {
        w.issue_move(id, at(0, 0)).unwrap();
    }
    for _ in 0..400 {
        w.advance();
    }
    for id in [a, b] {
        let u = w.unit(id).unwrap();
        assert!(w.config().valid_ground_position(u.position));
        assert!(distance(u.position, at(0, 0)) <= 3 * 1024 * 3 * 1024);
        assert!(w.movement_order(id).is_none());
    }
    assert!(distance(w.unit(a).unwrap().position, w.unit(b).unwrap().position) >= 410 * 410);
}

#[path = "aoe2_model/obstruction.rs"]
mod obstruction;
