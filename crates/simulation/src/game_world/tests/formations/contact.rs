use super::*;
use aoe_core::Formation;

#[test]
fn an_idle_members_contact_reaction_keeps_its_offensive_resume() {
    let mut w = wide_world();
    let ids = army(&mut w, 3);
    let enemy = w.spawn_militia(PlayerId(1), center(42, 40)).unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        aoe_core::Formation::Line,
        center(140, 40),
        false,
        true,
    )
    .unwrap();
    let slot = w.formation_destination_slot(ids[0]).unwrap();
    // A stopped member reacts through ordinary idle retaliation. Moving
    // members use the formation's bounded engage look, regardless of owner.
    let index = w.lookup[&ids[0]];
    w.units[index].state.moving = false;
    w.units[index].state.planning = false;
    w.units[index].state.task = UnitTask::Idle;
    w.retaliate(index, enemy, &mut Vec::new());
    assert_eq!(w.unit(ids[0]).unwrap().attack_target, Some(enemy));
    assert_eq!(
        w.combat.attackers[&ids[0]].resume.map(|resume| resume.slot),
        Some(slot)
    );
}

#[test]
fn ordinary_player_groups_can_share_a_pace_without_a_general() {
    let run = |limit| {
        let mut w = wide_world();
        let id = w.spawn_militia(PlayerId(0), center(40, 40)).unwrap();
        w.issue_formation_move(
            PlayerId(0),
            &[id],
            Formation::Line,
            center(180, 40),
            false,
            true,
        )
        .unwrap();
        if let Some(pace) = limit {
            let before = w.canonical_hash();
            assert!(w.issue_formation_pace(PlayerId(1), id, Some(pace)).is_err());
            assert!(
                w.issue_formation_pace(PlayerId(0), id, Some((0, 1)))
                    .is_err()
            );
            assert_eq!(before, w.canonical_hash());
            w.issue_formation_pace(PlayerId(0), id, Some(pace)).unwrap();
            assert_ne!(before, w.canonical_hash(), "pace is deterministic state");
        }
        for _ in 0..100 {
            w.advance();
        }
        (
            w.unit(id).unwrap().position.x,
            w.formation_anchor(id).unwrap().x,
        )
    };
    let (normal, _) = run(None);
    let (limited, anchor) = run(Some((15, 1)));
    assert!(
        limited < normal,
        "ordinary coordination slows this selection"
    );
    assert!(
        anchor - center(40, 40).x <= 1500,
        "the route anchor respects the cap"
    );
    assert!(
        limited > center(40, 40).x,
        "the coordinated group keeps advancing"
    );
}

/// A member that cannot fight back must keep marching with its attack-move
/// group. Fleeing would detach it with no slot to resume, stranding a ram or a
/// monk away from the army.
#[test]
fn an_attack_move_member_that_cannot_fight_back_keeps_marching_when_hit() {
    // A formation refuses villagers, Vassals, Stewards and ships
    // (`formation/selection.rs`), so the non-fighters that can actually march
    // under an attack-move are the ram and the monk.
    for kind in [UnitKind::BatteringRam, UnitKind::Monk] {
        let mut w = wide_world();
        w.set_fog_disabled(true);
        let mut ids = (0..4)
            .map(|n| {
                w.spawn_kind(PlayerId(0), UnitKind::Militia, center(40 + n, 40))
                    .unwrap()
            })
            .collect::<Vec<_>>();
        let carried = w.spawn_kind(PlayerId(0), kind, center(44, 40)).unwrap();
        ids.push(carried);
        w.issue_formation_move(
            PlayerId(0),
            &ids,
            Formation::Box,
            center(180, 40),
            false,
            true,
        )
        .unwrap();
        w.advance();
        let at = w.unit(carried).unwrap().position.tile_floor();
        // An enemy militia is not a ram's target, and a monk cannot attack.
        let enemy = w
            .spawn_kind(PlayerId(1), UnitKind::Militia, center(at.x + 1, at.y))
            .unwrap();
        w.units[w.lookup[&enemy]].state.stance = aoe_core::CombatStance::NoAttack;
        let mut changed = Vec::new();
        w.retaliate(w.lookup[&carried], enemy, &mut changed);
        assert!(
            w.formation(carried).is_some(),
            "{kind:?} left its attack-move group after being hit"
        );
        assert_eq!(
            w.unit(carried).unwrap().attack_target,
            None,
            "{kind:?} cannot fight back and must not acquire a target"
        );
    }
}

#[test]
fn attack_move_group_engages_every_archer_on_the_same_look() {
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let ids: Vec<_> = (0..200)
        .map(|n| {
            w.spawn_kind(
                PlayerId(0),
                UnitKind::Archer,
                center(65 + n % 14, 65 + n / 14),
            )
            .unwrap()
        })
        .collect();
    w.issue_formation_move(
        PlayerId(0),
        &ids,
        Formation::Box,
        center(140, 71),
        false,
        true,
    )
    .unwrap();
    for n in 0..300 {
        w.spawn_villager(PlayerId(1), center(65 + n % 14, 65 + n / 14))
            .unwrap();
    }
    w.tick.0 = (4 - u64::from(ids[0].0) % 4) % 4;
    w.engage_formations(&mut Vec::new());
    assert_eq!(
        ids.iter()
            .filter(|&&id| w.unit(id).unwrap().attack_target.is_some())
            .count(),
        ids.len()
    );
}

#[test]
fn a_stand_ground_marcher_does_not_break_formation_to_chase() {
    let mut w = wide_world();
    let guard = w.spawn_militia(PlayerId(0), center(40, 40)).unwrap();
    let enemy = w.spawn_militia(PlayerId(1), center(44, 40)).unwrap();
    w.issue_stance(PlayerId(0), &[guard], aoe_core::CombatStance::StandGround)
        .unwrap();
    w.issue_stance(PlayerId(1), &[enemy], aoe_core::CombatStance::NoAttack)
        .unwrap();
    w.issue_formation_move(
        PlayerId(0),
        &[guard],
        Formation::Line,
        center(80, 40),
        false,
        true,
    )
    .unwrap();
    w.tick.0 = (4 - u64::from(guard.0) % 4) % 4;
    w.engage_formations(&mut Vec::new());
    assert_eq!(w.unit(guard).unwrap().attack_target, None);
    assert_eq!(w.formation(guard), Some(Formation::Line));
}

#[test]
fn distant_attackers_do_not_reserve_all_engagements_around_an_enemy() {
    let own = PlayerId(0);
    let foe = PlayerId(1);
    let mut w = wide_world();
    w.set_fog_disabled(true);
    let target = w.spawn_militia(foe, center(43, 40)).unwrap();
    let marcher = w.spawn_militia(own, center(40, 40)).unwrap();
    for x in 120..132 {
        let distant = w.spawn_militia(own, center(x, 100)).unwrap();
        w.issue_attack_in_combat_phase(own, distant, target)
            .unwrap();
    }
    assert!(w.attack_spot_free(marcher, target));
    w.issue_formation_move(
        own,
        &[marcher],
        Formation::Line,
        center(80, 40),
        false,
        true,
    )
    .unwrap();
    w.tick.0 = (4 - u64::from(marcher.0) % 4) % 4;
    w.engage_formations(&mut Vec::new());
    assert_eq!(w.unit(marcher).unwrap().attack_target, Some(target));
    assert!(w.combat.attackers[&marcher].resume.is_some());
}
