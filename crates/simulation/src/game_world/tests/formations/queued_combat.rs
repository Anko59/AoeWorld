use super::*;
use aoe_core::{CombatStance, Formation};

fn near_waypoint(position: WorldPosition, waypoint: WorldPosition) -> bool {
    // Arrivals can use a neighbouring tile when another member occupies the target.
    position.x.abs_diff(waypoint.x) <= 1024 && position.y.abs_diff(waypoint.y) <= 1024
}

fn march() -> (
    GameWorld,
    [EntityId; 2],
    EntityId,
    WorldPosition,
    WorldPosition,
) {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = [center(40, 40), center(40, 41)]
        .map(|at| w.spawn_kind(PlayerId(0), UnitKind::Knight, at).unwrap());
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, center(49, 40))
        .unwrap();
    w.issue_stance(PlayerId(1), &[enemy], CombatStance::StandGround)
        .unwrap();

    let first = center(65, 40);
    let second = center(64, 62);
    let last = center(79, 62);
    for (at, queued, attack_move) in [(first, false, true), (second, true, false)] {
        w.issue_formation_move(PlayerId(0), &ids, Formation::Line, at, queued, attack_move)
            .unwrap();
    }
    for id in ids {
        w.issue_queued_leg(id, last, true).unwrap();
    }
    (w, ids, enemy, second, last)
}

#[test]
fn formations_keep_queued_legs_while_fighting_and_arrive_at_the_last_waypoint() {
    let (mut w, ids, enemy, second, last) = march();
    let initial = w.movement_waypoints(ids[0]);
    assert_eq!(w.movement_waypoints(ids[1])[..2], initial[..2]);
    assert_ne!(initial[0].order_id, 0);
    assert_ne!(initial[0].order_id, initial[1].order_id);
    assert_eq!(initial[2].order_id, 0);
    let mut fought = [false; 2];
    let mut resumed = [false; 2];
    let mut visited = [false; 2];
    for _ in 0..2400 {
        w.advance();
        for (n, id) in ids.into_iter().enumerate() {
            let unit = w.unit(id).unwrap();
            if unit.attack_target == Some(enemy) {
                fought[n] = true;
                let waypoints = w.move_waypoints(id);
                assert_eq!(waypoints.len(), 3, "the route vanished during combat");
                assert!(waypoints[0].1);
                assert_eq!(waypoints[1..], [(second, false), (last, true)]);
            }
            let markers = w.movement_waypoints(id);
            if unit.attack_target == Some(enemy) {
                assert_eq!(
                    markers[..2],
                    initial[..2],
                    "combat changed the shared waypoints"
                );
            }
            if near_waypoint(unit.position, second) {
                visited[n] = true;
            }
            if markers.first() == Some(&initial[1]) {
                resumed[n] = true;
            }
        }
    }
    assert_eq!(fought, [true; 2]);
    assert_eq!(resumed, [true; 2]);
    assert_eq!(visited, [true; 2]);
    assert!(w.unit(enemy).is_none_or(|u| u.hp == 0));
    for id in ids {
        assert!(near_waypoint(w.unit(id).unwrap().position, last));
        assert!(w.move_waypoints(id).is_empty());
    }
}

#[test]
fn stop_clears_a_fighting_members_march() {
    let (mut w, [id, ally], enemy, _, _) = march();
    for _ in 0..240 {
        w.advance();
        if w.unit(id).unwrap().attack_target == Some(enemy) {
            w.issue_stop(PlayerId(0), id).unwrap();
            assert!(w.move_waypoints(id).is_empty());
            assert_eq!(w.unit(id).unwrap().attack_target, None);
            assert!(!w.move_waypoints(ally).is_empty());
            return;
        }
    }
    panic!("the knight did not break off to fight");
}

/// Three shift-queued attack-move legs, three non-attacking enemies on leg
/// `on_leg`. Every member must reach each leg in order and fight on the way.
/// `scalar` sends one order per unit, as the client does for a lone unit.
fn three_attack_legs(kinds: &[UnitKind], watched: bool, on_leg: usize, scalar: bool, stagger: u32) {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let seat = PlayerId(5);
    w.set_human_seats(&[seat]);
    let look = if watched { (64, 60) } else { (200, 200) };
    w.set_human_views(&[crate::HumanView {
        player: seat,
        region: aoe_core::TileRect::from_xywh(look.0 - 16, look.1 - 10, 32, 20),
        unit_zoom: true,
    }]);
    let ids: Vec<_> = kinds
        .iter()
        .enumerate()
        .map(|(n, &kind)| {
            w.spawn_kind(PlayerId(0), kind, center(40, 40 + n as i32))
                .unwrap()
        })
        .collect();
    let legs = [center(65, 40), center(64, 62), center(79, 62)];
    let spot = [(63, 40), (64, 58), (77, 62)][on_leg];
    let enemies: Vec<_> = (0..3)
        .map(|n| {
            let enemy = w
                .spawn_kind(PlayerId(1), UnitKind::Militia, center(spot.0, spot.1 + n))
                .unwrap();
            w.issue_stance(PlayerId(1), &[enemy], CombatStance::NoAttack)
                .unwrap();
            enemy
        })
        .collect();
    let issue = |w: &mut GameWorld, n: usize| {
        let at = legs[n];
        if scalar {
            for &id in &ids {
                if n == 0 {
                    w.issue_attack_move(id, at).unwrap();
                } else {
                    w.issue_queued_leg(id, at, true).unwrap();
                }
            }
        } else {
            w.issue_formation_move(PlayerId(0), &ids, Formation::Line, at, n > 0, true)
                .unwrap();
        }
    };
    let mut order = vec![Vec::new(); ids.len()];
    for tick in 0..5000_u32 {
        for n in 0..3 {
            if tick == n as u32 * stagger {
                issue(&mut w, n);
            }
        }
        w.advance();
        for (n, &id) in ids.iter().enumerate() {
            let position = w.unit(id).unwrap().position;
            for (leg, at) in legs.into_iter().enumerate() {
                let near = position.x.abs_diff(at.x) <= 4096 && position.y.abs_diff(at.y) <= 4096;
                if near && order[n].last() != Some(&leg) {
                    order[n].push(leg);
                }
            }
        }
    }
    let label =
        format!("watched {watched}, enemies on leg {on_leg}, scalar {scalar}, stagger {stagger}");
    for enemy in enemies {
        assert!(
            w.unit(enemy).is_none_or(|u| u.hp == 0),
            "{label}: enemy lives"
        );
    }
    for (n, &id) in ids.iter().enumerate() {
        assert_eq!(
            order[n],
            [0, 1, 2],
            "{label}: {:?} legs out of order",
            kinds[n]
        );
        assert!(
            w.move_waypoints(id).is_empty(),
            "{label}: {:?} kept a leg",
            kinds[n]
        );
    }
}

#[test]
fn a_group_runs_three_queued_attack_move_legs_in_order_watched_or_not() {
    for watched in [true, false] {
        for on_leg in 0..3 {
            for stagger in [0, 40, 300] {
                three_attack_legs(&[UnitKind::Militia; 4], watched, on_leg, false, stagger);
            }
        }
    }
}

#[test]
fn a_mixed_speed_army_runs_three_queued_attack_move_legs_in_order() {
    let kinds = [
        UnitKind::Militia,
        UnitKind::Knight,
        UnitKind::Archer,
        UnitKind::Knight,
    ];
    for watched in [true, false] {
        for on_leg in 0..3 {
            for stagger in [0, 40, 300] {
                three_attack_legs(&kinds, watched, on_leg, false, stagger);
            }
        }
    }
}

#[test]
fn units_ordered_one_by_one_run_three_queued_attack_move_legs_in_order() {
    let kinds = [UnitKind::Militia, UnitKind::Knight];
    for watched in [true, false] {
        for on_leg in 0..3 {
            for stagger in [0, 40, 300] {
                three_attack_legs(&kinds, watched, on_leg, true, stagger);
            }
        }
    }
}

/// Everyone leaves the block to fight, and the soldiers are free again on
/// different ticks. The army must still be one army in the shape the player
/// chose, on this leg and on the next.
fn army_after_a_fight(form: Formation, kinds: &[UnitKind]) {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids = (0..24)
        .map(|n| {
            let kind = kinds[n as usize % kinds.len()];
            w.spawn_kind(PlayerId(0), kind, center(40 + n % 6, 40 + n / 6))
                .unwrap()
        })
        .collect::<Vec<_>>();
    let enemies = (0..6)
        .map(|n| {
            w.spawn_unit(PlayerId(1), center(60 + n % 2, 38 + n))
                .unwrap()
        })
        .collect::<Vec<_>>();
    let (first, second) = (center(120, 42), center(120, 90));
    for (at, queued) in [(first, false), (second, true)] {
        w.issue_formation_move(PlayerId(0), &ids, form, at, queued, true)
            .unwrap();
    }
    let mut left = 0;
    let mut checked = [false; 2];
    for _ in 0..4000 {
        w.advance();
        let alive = ids
            .iter()
            .copied()
            .filter(|&id| w.unit(id).is_some_and(|u| u.hp > 0))
            .collect::<Vec<_>>();
        left = left.max(
            alive
                .iter()
                .filter(|&&id| w.formation(id).is_none())
                .count(),
        );
        if enemies
            .iter()
            .any(|&id| w.unit(id).is_some_and(|u| u.hp > 0))
        {
            continue;
        }
        let x = alive
            .iter()
            .map(|&id| w.unit(id).unwrap().position.tile_floor().x)
            .min();
        let y = alive
            .iter()
            .map(|&id| w.unit(id).unwrap().position.tile_floor().y)
            .min();
        for (n, due) in [x > Some(80), y > Some(60)].into_iter().enumerate() {
            if due && !checked[n] {
                checked[n] = true;
                let carrier = w.units[w.lookup[&alive[0]]].formation;
                assert!(carrier.is_some());
                for &id in &alive {
                    assert_eq!(w.units[w.lookup[&id]].formation, carrier, "leg {n}");
                    assert_eq!(w.formation(id), Some(form));
                }
            }
        }
    }
    assert!(left >= 12, "only {left} soldiers left the block to fight");
    assert_eq!(checked, [true; 2]);
}

#[test]
fn an_army_is_one_formation_again_after_a_fight() {
    for form in [
        Formation::Line,
        Formation::Box,
        Formation::Staggered,
        Formation::Flank,
    ] {
        army_after_a_fight(form, &[UnitKind::Militia, UnitKind::Archer]);
    }
}
