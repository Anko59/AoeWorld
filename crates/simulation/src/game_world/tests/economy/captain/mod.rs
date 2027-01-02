use super::*;
use crate::{Age, CaptainState, Stockpile};

mod companies;
mod engage;
mod general;
mod group_commands;
mod march_priority;
mod mind;
mod nonsense;
mod orders;
mod snapshot;
mod stances;
mod standing_orders;
mod succession;
mod training;

fn setup() -> (GameWorld, EntityId) {
    let (mut w, _, _) = village();
    let p = w.economy.players.get_mut(&PlayerId(0)).unwrap();
    p.age = Age::Castle;
    p.stockpile = Stockpile {
        food: 10_000,
        wood: 10_000,
        gold: 10_000,
        stone: 10_000,
    };
    let castle = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Castle,
            aoe_core::TileRect::from_xywh(90, 90, 4, 4),
            true,
        )
        .unwrap();
    for i in 0..30 {
        w.insert_building(
            PlayerId(0),
            BuildingKind::House,
            TileRect::from_xywh(10 + 3 * (i % 10), 10 + 3 * (i / 10), 2, 2),
            true,
        )
        .unwrap();
    }
    (w, castle)
}
fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}
fn soldier(w: &mut GameWorld, kind: UnitKind, x: i32, y: i32) -> EntityId {
    w.spawn_kind(PlayerId(0), kind, at(x, y)).unwrap()
}
fn decide(w: &mut GameWorld) {
    w.tick.0 += 10;
    // This helper advances only decisions. Each new tick must still receive
    // the same shared route/firing-position allowance as a full world tick.
    w.refill_route_budgets();
    w.advance_captains(&mut Vec::new());
}
#[test]
fn stop_cancels_the_army_march_and_death_releases_command() {
    let (mut w, _) = setup();
    let member = soldier(&mut w, UnitKind::Militia, 100, 100);
    let g = soldier(&mut w, UnitKind::Captain, 102, 102);
    w.issue_move(g, at(145, 103)).unwrap();
    decide(&mut w);
    w.issue_stop(PlayerId(0), g).unwrap();
    decide(&mut w);
    assert!(w.movement_order(member).is_none());
    assert!(w.formation(member).is_none());
    w.kill_unit(w.lookup[&g]);
    assert_eq!(w.captain_controller(member), None);
    assert_eq!(w.captain_status(g), None);
}

#[test]
fn cancelled_recruitment_releases_reservations_and_never_overfills() {
    let (mut w, _) = setup();
    // House a full 200-soldier army, its Captain and the starting villagers.
    for i in 0..10 {
        w.insert_building(
            PlayerId(0),
            BuildingKind::House,
            TileRect::from_xywh(10 + 3 * i, 19, 2, 2),
            true,
        )
        .unwrap();
    }
    let barracks = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Barracks,
            aoe_core::TileRect::from_xywh(110, 80, 3, 3),
            true,
        )
        .unwrap();
    for n in 0..199 {
        soldier(&mut w, UnitKind::Militia, 100 + n % 10, 100 + n / 10);
    }
    let g = soldier(&mut w, UnitKind::Captain, 105, 105);
    w.issue_captain_training(PlayerId(0), g, true).unwrap();
    decide(&mut w);
    assert_eq!(w.building(barracks).unwrap().production_queue.len(), 1);
    decide(&mut w);
    assert_eq!(w.building(barracks).unwrap().production_queue.len(), 1);
    assert!(
        !w.captain_status(g).unwrap().training,
        "full army: switched off"
    );
    w.cancel_production_head_for_test(PlayerId(0), barracks)
        .unwrap();
    decide(&mut w);
    assert!(w.building(barracks).unwrap().production_queue.is_empty());
    w.issue_captain_training(PlayerId(0), g, true).unwrap();
    decide(&mut w);
    assert_eq!(w.building(barracks).unwrap().production_queue.len(), 1);
    advance(&mut w, 500);
    assert_eq!(
        w.captain_status(g).unwrap().army_size,
        200,
        "queue {:?}, captain {:?}, hz {}",
        w.building(barracks).unwrap().production_queue,
        w.unit(g),
        w.config.tick_hz
    );
    assert!(w.building(barracks).unwrap().production_queue.is_empty());
}

#[test]
fn each_captain_gets_one_decision_per_cycle() {
    let (mut w, _) = setup();
    // Exercise multiple leaders in each of the ten phases.
    const ARMIES: u16 = 30;
    let leaders: std::collections::BTreeSet<_> = (0..ARMIES)
        .map(|n| {
            w.spawn_kind(
                PlayerId(n),
                UnitKind::Captain,
                at(100 + n as i32 % 20, 100 + n as i32 / 20),
            )
            .unwrap()
        })
        .collect();
    // Isolate decision admission from combat, which can journal a Captain
    // again when it issues an order to that same unit.
    for id in &leaders {
        w.economy.captains.armies.get_mut(id).unwrap().solo = true;
    }
    let mut visited = std::collections::BTreeSet::new();
    for tick in 10..20 {
        w.tick.0 = tick;
        let mut changed = Vec::new();
        w.advance_captains(&mut changed);
        let work = w.captain_work();
        assert_eq!(work.captains, 3);
        assert!(work.unit_visits <= 1024 * work.captains);
        assert!(work.building_visits <= (625 + 128) * work.captains);
        for id in changed {
            assert!(visited.insert(id), "a Captain ran twice in one cycle");
        }
    }
    assert_eq!(visited, leaders);
}
