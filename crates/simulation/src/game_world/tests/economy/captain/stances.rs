use super::*;
use aoe_core::CombatStance;

fn army() -> (GameWorld, EntityId, Vec<(EntityId, CombatStance)>) {
    let (mut w, _) = setup();
    let members = (0..24)
        .map(|n| {
            let id = soldier(&mut w, UnitKind::Knight, 100 + n % 6, 100 + n / 6);
            let stance = [
                CombatStance::Aggressive,
                CombatStance::StandGround,
                CombatStance::Defensive,
                CombatStance::NoAttack,
            ][n as usize % 4];
            w.issue_stance(PlayerId(0), &[id], stance).unwrap();
            (id, stance)
        })
        .collect();
    let g = soldier(&mut w, UnitKind::Captain, 104, 104);
    (w, g, members)
}

fn restored(w: &GameWorld, members: &[(EntityId, CombatStance)]) {
    for &(id, stance) in members {
        assert_eq!(w.unit(id).unwrap().stance, stance, "soldier {id:?}");
    }
}

#[test]
fn even_a_badly_hurt_army_stands_and_fights() {
    let (mut w, g, members) = army();
    for id in members.iter().map(|m| m.0).chain([g]) {
        w.units[w.lookup[&id]].state.hp = 1;
    }
    w.spawn_kind(PlayerId(1), UnitKind::Knight, at(110, 104))
        .unwrap();
    decide(&mut w);
    assert_eq!(w.captain_status(g).unwrap().state, CaptainState::Fighting);
    restored(&w, &members);
    assert!(
        members
            .iter()
            .any(|&(id, _)| { w.movement_goal(id).is_some_and(|p| p.x > at(104, 104).x) })
    );
    let (loaded, report) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, world());
    assert_eq!(report.units_lost, 0, "{report:?}");
    restored(&loaded, &members);
}
