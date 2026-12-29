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
    let g = soldier(&mut w, UnitKind::General, 104, 104);
    (w, g, members)
}

fn retreat(w: &mut GameWorld, g: EntityId) {
    // A broken army, not a wounded commander, goes home (#1934).
    let friends: Vec<_> = w
        .units()
        .filter(|u| u.player == PlayerId(0))
        .map(|u| u.id)
        .collect();
    for id in friends {
        w.units[w.lookup[&id]].state.hp = 1;
    }
    w.spawn_kind(PlayerId(1), UnitKind::Militia, at(110, 104))
        .unwrap();
    decide(w);
    assert_eq!(w.general_status(g).unwrap().state, GeneralState::Retreating);
}

fn restored(w: &GameWorld, members: &[(EntityId, CombatStance)]) {
    for &(id, stance) in members {
        assert_eq!(w.unit(id).unwrap().stance, stance, "soldier {id:?}");
    }
}

/// A soldier saved during a retreat used to keep the retreat's stance for good.
#[test]
fn after_a_load_soldiers_of_a_retreat_have_their_own_stance() {
    let (mut w, g, members) = army();
    retreat(&mut w, g);
    let changed = |&&(id, own): &&(EntityId, CombatStance)| w.unit(id).unwrap().stance != own;
    assert!(members.iter().filter(changed).count() > 6);
    let (loaded, report) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, world());
    assert_eq!(report.units_lost, 0, "{report:?}");
    restored(&loaded, &members);
}
