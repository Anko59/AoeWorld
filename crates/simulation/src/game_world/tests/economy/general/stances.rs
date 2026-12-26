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

#[test]
fn a_wounded_general_alone_does_not_send_the_army_home() {
    let (mut w, g, _) = army();
    w.units[w.lookup[&g]].state.hp = 1;
    w.spawn_kind(PlayerId(1), UnitKind::Militia, at(110, 104))
        .unwrap();
    decide(&mut w);
    assert_eq!(w.general_status(g).unwrap().state, GeneralState::Fighting);
}

fn restored(w: &GameWorld, members: &[(EntityId, CombatStance)]) {
    for &(id, stance) in members {
        assert_eq!(w.unit(id).unwrap().stance, stance, "soldier {id:?}");
    }
}

#[test]
fn stop_restores_stances_and_cancels_retreat_without_a_destination() {
    let (mut w, g, members) = army();
    retreat(&mut w, g);
    let enemies: Vec<_> = w
        .units()
        .filter(|u| u.player == PlayerId(1))
        .map(|u| u.id)
        .collect();
    for id in enemies {
        w.kill_unit(w.lookup[&id]);
    }
    w.units[w.lookup[&g]].state.hp = w.unit(g).unwrap().max_hp;
    w.issue_stop(PlayerId(0), g).unwrap();
    restored(&w, &members);
    decide(&mut w);
    restored(&w, &members);
    assert_eq!(w.general_status(g).unwrap().state, GeneralState::Idle);
    assert!(
        members
            .iter()
            .all(|&(id, _)| w.movement_order(id).is_none())
    );
}

#[test]
fn march_arrival_restores_stance() {
    let (mut w, _) = setup();
    let id = soldier(&mut w, UnitKind::Militia, 100, 100);
    let g = soldier(&mut w, UnitKind::General, 102, 100);
    w.issue_move(g, at(112, 100)).unwrap();
    advance(&mut w, 1000);
    assert!(!w.unit(id).unwrap().moving);
    assert_eq!(w.unit(id).unwrap().stance, CombatStance::Aggressive);
}

#[test]
fn retreat_without_a_destination_restores_the_whole_army_when_safe() {
    let (mut w, g, members) = army();
    retreat(&mut w, g);
    let enemy = w.units().find(|u| u.player == PlayerId(1)).unwrap().id;
    w.kill_unit(w.lookup[&enemy]);
    w.units[w.lookup[&g]].state.hp = w.unit(g).unwrap().max_hp;
    w.tick.0 += 100;
    decide(&mut w);
    assert_eq!(w.general_status(g).unwrap().state, GeneralState::Idle);
    restored(&w, &members);
}

#[test]
fn wounded_general_can_replace_withdrawal_with_a_wall_breach() {
    let (mut w, g, _) = army();
    w.set_fog_disabled(true);
    w.units[w.lookup[&g]].state.hp = 1;
    w.insert_building(
        PlayerId(1),
        BuildingKind::House,
        TileRect::from_xywh(109, 100, 2, 2),
        true,
    )
    .unwrap();
    let wall = w
        .insert_building(
            PlayerId(1),
            BuildingKind::PalisadeWall,
            TileRect::from_xywh(108, 104, 1, 1),
            true,
        )
        .unwrap();
    let original = w.unit(g).unwrap().stance;
    for _ in 0..3 {
        decide(&mut w);
    }
    assert_eq!(w.general_status(g).unwrap().state, GeneralState::Fighting);
    assert_eq!(w.unit(g).unwrap().stance, CombatStance::NoAttack);

    w.issue_player_formation_move(
        PlayerId(0),
        &[g],
        aoe_core::Formation::Line,
        at(108, 104),
        false,
        true,
    )
    .unwrap();
    assert_eq!(w.unit(g).unwrap().stance, original);
    advance(&mut w, 1_200);
    assert!(w.building(wall).is_none());
}

#[test]
fn release_and_general_removal_restore_stances_without_another_adopter() {
    for remove_leader in [false, true] {
        let (mut w, g, members) = army();
        w.issue_move(g, at(145, 104)).unwrap();
        decide(&mut w);
        if remove_leader {
            w.remove_unit(g);
            restored(&w, &members);
        } else {
            let (id, original) = members[1];
            w.forget_general(id);
            assert_eq!(w.general_controller(id), None);
            assert_eq!(w.unit(id).unwrap().stance, original);
        }
    }
}

#[test]
fn a_general_beside_an_ally_stays_idle() {
    let (mut w, g, members) = army();
    w.initialize_village(PlayerId(1), TileCoord::new(160, 160))
        .unwrap();
    w.set_diplomatic_stance(PlayerId(0), PlayerId(1), crate::DiplomaticStance::Ally)
        .unwrap();
    w.spawn_kind(PlayerId(1), UnitKind::Militia, at(110, 104))
        .unwrap();
    decide(&mut w);
    assert_eq!(w.general_status(g).unwrap().state, GeneralState::Idle);
    assert!(
        members
            .iter()
            .all(|&(id, _)| w.movement_order(id).is_none()),
        "the army marches at its ally"
    );
}

#[test]
fn a_general_fights_back_when_only_the_other_side_declared_war() {
    let (mut w, g, _) = army();
    w.initialize_village(PlayerId(1), TileCoord::new(160, 160))
        .unwrap();
    for (from, to, stance) in [
        (1, 0, crate::DiplomaticStance::Enemy),
        (0, 1, crate::DiplomaticStance::Neutral),
    ] {
        w.set_diplomatic_stance(PlayerId(from), PlayerId(to), stance)
            .unwrap();
    }
    w.spawn_kind(PlayerId(1), UnitKind::Militia, at(110, 104))
        .unwrap();
    decide(&mut w);
    assert_ne!(w.general_status(g).unwrap().state, GeneralState::Idle);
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
