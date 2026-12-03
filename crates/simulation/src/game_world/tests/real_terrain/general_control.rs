//! Owner orders through a seeded map with a wooded, single-deck river crossing.
use super::*;
use crate::game_world::terrain_fixtures::{Command, build};
use aoe_core::Formation;

fn order(w: &mut GameWorld, ids: &[EntityId], goal: WorldPosition, queued: bool) {
    w.issue_player_formation_move(PlayerId(0), ids, Formation::Line, goal, queued, queued)
        .unwrap();
}

fn objective(f: &crate::game_world::terrain_fixtures::Fixture) -> WorldPosition {
    let Command::General(_, goal) = f.commands[0] else {
        panic!("expected a General's march");
    };
    goal
}

#[test]
fn general_control_keeps_the_whole_army_across_a_wooded_bridge_and_queued_turn() {
    let mut f = build("forest-bridge");
    let g = f.primary;
    let first = objective(&f);
    let second = center(218, 158);
    assert_eq!(f.world.general_status(g).unwrap().army_size, 100);
    assert!((f.world.unit(g).unwrap().position.x - first.x).abs() > 50 * 1024);
    let selection = [g, f.ids[0]];
    order(&mut f.world, &selection, first, false);
    order(&mut f.world, &selection, second, true);
    assert_eq!(f.world.move_destinations(g), [first, second]);
    assert!(f.world.move_destinations(f.ids[0]).is_empty());
    let mut crossed = std::collections::BTreeSet::new();
    let mut lost = std::collections::BTreeSet::new();
    let mut on_turn = None;
    let mut arrived = 0;
    for tick in 1..=12_000 {
        f.world.advance();
        for &id in f.ids.iter().filter(|&&id| id != g) {
            if f.world.general_controller(id) != Some(g) {
                lost.insert(id);
            }
            if f.world
                .unit(id)
                .is_some_and(|u| u.position.tile_floor().x + u.position.tile_floor().y > 252)
            {
                crossed.insert(id);
            }
        }
        if f.world.economy.generals.armies[&g].destination == Some(second) {
            on_turn.get_or_insert_with(|| {
                let settled = f
                    .ids
                    .iter()
                    .filter(|&&id| id != g)
                    .filter(|&&id| {
                        f.world.unit(id).is_some_and(|u| {
                            !u.moving
                                && !u.planning
                                && f.world.formation_destination_slot(id) == Some(u.position)
                        })
                    })
                    .count();
                (tick, crossed.len(), settled)
            });
        }
        if on_turn.is_some() {
            arrived = f
                .ids
                .iter()
                .filter(|&&id| {
                    let u = f.world.unit(id).unwrap();
                    !u.moving
                        && !u.planning
                        && (u.position.x - second.x).abs() <= 40 * 1024
                        && (u.position.y - second.y).abs() <= 40 * 1024
                        && f.world.formation_destination_slot(id) == Some(u.position)
                })
                .count();
            if arrived == f.ids.len() {
                break;
            }
        }
    }
    eprintln!(
        "wooded bridge: crossed={}, lost={}, queue turn={on_turn:?}, final arrivals={arrived}/101",
        crossed.len(),
        lost.len()
    );
    assert_eq!(lost.len(), 0);
    assert_eq!(crossed.len(), 100);
    assert_eq!(
        on_turn.map(|(_, crossed, settled)| (crossed, settled)),
        Some((100, 100))
    );
    assert_eq!(arrived, 101);
    for _ in 0..20 {
        f.world.advance();
    }
    assert!(f.world.move_waypoints(g).is_empty());
}

#[test]
fn general_control_keeps_an_independently_ordered_soldier_out_of_the_march() {
    let mut f = build("forest-bridge");
    let g = f.primary;
    let soldier = f.ids[0];
    let goal = objective(&f);
    let own = center(45, 59);
    order(&mut f.world, &[g], goal, false);
    for _ in 0..40 {
        f.world.advance();
    }
    order(&mut f.world, &[soldier], own, false);
    let mut overrides = 0;
    for _ in 0..200 {
        f.world.advance();
        overrides += usize::from(
            f.world.general_controller(soldier).is_some()
                || f.world.movement_goal(soldier).is_some_and(|p| p != own),
        );
    }
    eprintln!("detached soldier: {overrides} overridden ticks in 10 seconds");
    assert_eq!(overrides, 0);
    assert_eq!(f.world.economy.generals.armies[&g].destination, Some(goal));
    assert_eq!(f.world.general_status(g).unwrap().army_size, 99);
}

#[test]
fn general_control_owner_march_beats_a_real_vassal_defence_call() {
    let mut f = build("forest-bridge");
    let g = f.primary;
    let goal = objective(&f);
    let w = &mut f.world;
    let castle = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Castle,
            TileRect::from_xywh(53, 52, 4, 4),
            true,
        )
        .unwrap();
    let v = w
        .spawn_kind(PlayerId(0), UnitKind::Vassal, center(52, 54))
        .unwrap();
    w.issue_garrison(PlayerId(0), v, castle).unwrap();
    for _ in 0..10 {
        w.advance();
    }
    w.issue_vassal_settings(PlayerId(0), v, crate::VassalSettings::new(50, 50, 0))
        .unwrap();
    order(w, &[g], goal, false);
    let rear = center(19, 70);
    let enemy = w.spawn_kind(PlayerId(1), UnitKind::Militia, rear).unwrap();
    w.issue_stance(PlayerId(1), &[enemy], aoe_core::CombatStance::NoAttack)
        .unwrap();
    let mut overrides = 0;
    let mut alert = false;
    for _ in 0..200 {
        w.advance();
        alert |= w.vassal_status(v).unwrap().alert;
        overrides += usize::from(w.economy.generals.armies[&g].destination != Some(goal));
    }
    eprintln!("Vassal defence: alert={alert}, {overrides} overridden ticks in 10 seconds");
    assert!(alert);
    assert_eq!(overrides, 0);
    assert_eq!(w.vassal_status(v).unwrap().responding, 0);
    w.issue_stop(PlayerId(0), g).unwrap();
    for _ in 0..20 {
        w.advance();
    }
    assert_eq!(w.vassal_status(v).unwrap().responding, 1);
    order(w, &[g], goal, false);
    for _ in 0..40 {
        w.advance();
    }
    assert_eq!(w.vassal_status(v).unwrap().responding, 0);
    assert_eq!(w.economy.generals.armies[&g].destination, Some(goal));
}
