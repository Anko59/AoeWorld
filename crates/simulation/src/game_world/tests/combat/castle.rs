//! Integer Castle mechanics; values from the local licensed DE VER 8.9 DAT.
use super::*;
use crate::{Age, Tech, UnitKind};
fn castle() -> GameWorld {
    let mut w = world();
    super::military::feudal(&mut w);
    w.complete_research(PlayerId(0), Tech::CastleAge, &mut Vec::new());
    assert_eq!(w.player_economy(PlayerId(0)).unwrap().age, Age::Castle);
    w
}

#[test]
fn mangonel_splash_is_local_includes_friendly_fire_and_replays() {
    fn run() -> ([u16; 3], [u8; 32]) {
        let mut w = castle();
        let m = w
            .spawn_kind(PlayerId(0), UnitKind::Mangonel, at(100, 100))
            .unwrap();
        let target = w
            .spawn_kind(PlayerId(1), UnitKind::Knight, at(105, 100))
            .unwrap();
        let nearby = w
            .spawn_kind(PlayerId(0), UnitKind::Knight, at(105, 101))
            .unwrap();
        let far = w
            .spawn_kind(PlayerId(1), UnitKind::Knight, at(110, 100))
            .unwrap();
        w.issue_attack(PlayerId(0), m, target).unwrap();
        advance(&mut w, 30);
        (
            [target, nearby, far].map(|id| w.unit(id).unwrap().hp),
            w.canonical_hash(),
        )
    }
    let (hp, hash) = run();
    assert!(hp[0] < 100 && hp[1] < 100);
    assert_eq!(hp[2], 100);
    assert_eq!((hp, hash), run());
}

#[test]
fn monk_heals_injured_owned_units_without_overhealing_or_healing_enemies() {
    let mut w = castle();
    let monk = w
        .spawn_kind(PlayerId(0), UnitKind::Monk, at(100, 100))
        .unwrap();
    let friend = w
        .spawn_kind(PlayerId(0), UnitKind::Knight, at(102, 100))
        .unwrap();
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Knight, at(102, 101))
        .unwrap();
    for id in [friend, enemy] {
        let i = w.lookup[&id];
        w.units[i].state.hp = 90;
        // This fixture measures healing, with both armies holding fire.
        let player = w.unit(id).unwrap().player;
        w.issue_stance(player, &[id], aoe_core::CombatStance::NoAttack)
            .unwrap();
    }
    let ticks = 5 * w.config().tick_hz;
    advance(&mut w, ticks);
    assert_eq!(w.unit(friend).unwrap().hp, 100);
    assert_eq!(w.unit(enemy).unwrap().hp, 90);
    assert_eq!(w.unit(monk).unwrap().hp, 30);
}

#[test]
fn ballistics_leads_a_moving_target_but_unresearched_arrows_miss() {
    fn shot(ballistics: bool) -> u16 {
        let mut w = castle();
        if ballistics {
            w.complete_research(PlayerId(0), Tech::Ballistics, &mut Vec::new());
        }
        let archer = w
            .spawn_kind(PlayerId(0), UnitKind::Crossbowman, at(100, 100))
            .unwrap();
        let victim = w
            .spawn_kind(PlayerId(1), UnitKind::Knight, at(104, 100))
            .unwrap();
        let i = w.lookup[&victim];
        w.issue_move(victim, at(104, 110)).unwrap();
        for _ in 0..2 {
            w.advance();
        }
        w.issue_attack(PlayerId(0), archer, victim).unwrap();
        w.advance();
        let p = *w.projectiles().next().unwrap();
        let delta = w.units[i].state.position.y - w.units[i].state.previous_position.y;
        w.units[i].state.position.y += ((p.impact.0 - w.tick.0) as i32) * delta;
        w.issue_stop(PlayerId(1), victim).unwrap();
        w.tick = aoe_core::Tick(p.impact.0 - 1);
        w.advance();
        w.unit(victim).unwrap().hp
    }
    assert_eq!(shot(false), 100);
    assert_eq!(shot(true), 97);
}
