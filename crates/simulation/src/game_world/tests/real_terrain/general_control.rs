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
