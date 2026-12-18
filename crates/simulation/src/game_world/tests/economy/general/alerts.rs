//! Hierarchy alerts (#2024) of a General: engaged once per debounce window, killed with where
//! to train another.
use super::*;
use aoe_core::{AlertKind, AlertRole, HierarchyAlert};

fn alerts(w: &GameWorld, player: PlayerId) -> Vec<HierarchyAlert> {
    w.hierarchy_alerts(player)
        .map(|log| log.to_vec())
        .unwrap_or_default()
}

#[test]
fn an_engaged_general_is_one_urgent_alert_per_debounce_window_for_its_owner() {
    let (mut w, _) = setup();
    for n in 0..30 {
        soldier(&mut w, UnitKind::Militia, 100 + n % 8, 100 + n / 8);
    }
    let g = soldier(&mut w, UnitKind::General, 104, 108);
    for n in 0..4 {
        let id = w
            .spawn_kind(PlayerId(1), UnitKind::Militia, at(124 + n * 3, 104))
            .unwrap();
        w.units[w.lookup[&id]].state.stance = aoe_core::CombatStance::StandGround;
        w.combat.quiet.wake(id);
    }
    w.issue_move(g, at(160, 106)).unwrap();
    let hz = u64::from(w.config().tick_hz);
    for _ in 0..(20 * hz) {
        w.advance();
    }
    let log = alerts(&w, PlayerId(0));
    let attacked: Vec<_> = log
        .iter()
        .filter(|alert| alert.kind == AlertKind::ManagerAttacked)
        .collect();
    assert_eq!(attacked.len(), 1, "{log:?}");
    assert_eq!(attacked[0].subject, Some(g));
    assert_eq!(attacked[0].role, Some(AlertRole::General));
    assert!(attacked[0].text.starts_with("Your General is engaged"));
    assert!(alerts(&w, PlayerId(1)).is_empty());
    for _ in 0..(60 * hz) {
        w.advance();
    }
    let ticks: Vec<u64> = alerts(&w, PlayerId(0))
        .iter()
        .filter(|alert| alert.kind == AlertKind::ManagerAttacked)
        .map(|alert| alert.tick.0)
        .collect();
    assert!(
        ticks.windows(2).all(|pair| pair[1] - pair[0] >= 30 * hz),
        "{ticks:?}"
    );
}

#[test]
fn a_general_killed_names_where_to_train_another() {
    let (mut w, _) = setup();
    let g = soldier(&mut w, UnitKind::General, 104, 108);
    w.kill_unit(w.lookup[&g]);
    let log = alerts(&w, PlayerId(0));
    assert_eq!(log.len(), 1, "{log:?}");
    assert_eq!(log[0].kind, AlertKind::ManagerKilled);
    assert_eq!(log[0].subject, Some(g));
    assert!(log[0].text.contains("Train another at a Castle"));
}

#[test]
fn a_general_the_owner_deletes_is_no_alert() {
    let (mut w, _) = setup();
    let g = soldier(&mut w, UnitKind::General, 104, 108);
    w.issue_delete(PlayerId(0), &[g]).unwrap();
    assert!(alerts(&w, PlayerId(0)).is_empty());
}
