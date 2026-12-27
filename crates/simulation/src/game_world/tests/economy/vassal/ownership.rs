use super::*;
use aoe_core::CombatStance;

fn at(x: i32, y: i32) -> WorldPosition {
    WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap()
}

fn soldier() -> (GameWorld, EntityId, EntityId, EntityId) {
    let (mut w, v, castle) = setup();
    w.set_fog_disabled(true);
    let id = w
        .spawn_kind(PlayerId(0), UnitKind::Knight, at(98, 100))
        .unwrap();
    w.issue_stance(PlayerId(0), &[id], CombatStance::NoAttack)
        .unwrap();
    advance(&mut w, 20);
    assert_eq!(w.vassal_controller(id), Some(v));
    (w, v, castle, id)
}

#[test]
fn vassal_owner_repeated_attack_releases_control() {
    let (mut w, _, _, id) = soldier();
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Knight, at(140, 100))
        .unwrap();
    w.economy.stewards.automatic = true;
    w.issue_attack(PlayerId(0), id, enemy).unwrap();
    w.economy.stewards.automatic = false;
    assert!(w.vassal_controller(id).is_some());
    w.issue_attack(PlayerId(0), id, enemy).unwrap();
    assert_eq!(w.vassal_controller(id), None);
    advance(&mut w, 40);
    assert_eq!(w.unit(id).unwrap().attack_target, Some(enemy));
}

#[test]
fn vassal_owner_attack_outside_territory_keeps_the_owner_target() {
    let (mut w, _, _, id) = soldier();
    let enemy = w
        .spawn_kind(PlayerId(1), UnitKind::Knight, at(140, 100))
        .unwrap();
    w.issue_attack(PlayerId(0), id, enemy).unwrap();
    advance(&mut w, 40);
    assert_eq!(w.vassal_controller(id), None);
    assert_eq!(w.unit(id).unwrap().attack_target, Some(enemy));
}

#[test]
fn vassal_owner_stop_is_not_recruited_again_even_during_an_alert() {
    let (mut w, v, _, id) = soldier();
    w.issue_stop(PlayerId(0), id).unwrap();
    w.spawn_kind(PlayerId(1), UnitKind::Knight, at(110, 92))
        .unwrap();
    advance(&mut w, 100);
    assert!(w.vassal_status(v).unwrap().alert);
    assert_eq!(
        w.vassal_controller(id),
        None,
        "Stop must survive future recruitment passes"
    );
    assert_eq!(w.unit(id).unwrap().task, UnitTask::Idle);
    assert_eq!(w.unit(id).unwrap().attack_target, None);
}

#[test]
fn vassal_automatic_defence_keeps_control_of_its_soldiers() {
    let (mut w, _, _, id) = soldier();
    w.spawn_kind(PlayerId(1), UnitKind::Knight, at(110, 92))
        .unwrap();
    advance(&mut w, 40);
    assert!(w.vassal_controller(id).is_some());
    assert!(w.unit(id).unwrap().attack_target.is_some());
}

#[test]
fn vassal_ownership_replay_agrees_with_one_and_four_workers() {
    let run = |workers| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(workers)
            .build()
            .unwrap()
            .install(|| {
                let (mut w, _) = GameWorld::vassal_defense_demo(Seed(7)).unwrap();
                let soldier = w.units().find(|u| u.kind == UnitKind::Militia).unwrap().id;
                let mut hashes = Vec::new();
                for tick in 0..6_000 {
                    w.advance();
                    if tick == 40 {
                        assert!(w.vassal_controller(soldier).is_some());
                        w.issue_stop(PlayerId(0), soldier).unwrap();
                        hashes.push(w.canonical_hash());
                    }
                    if tick == 4_000 {
                        hashes.push(w.canonical_hash());
                    }
                }
                hashes.push(w.canonical_hash());
                hashes
            })
    };
    assert_eq!(
        run(1),
        run(4),
        "Vassal manual control, recall and return must agree with one and four workers"
    );
}

#[test]
fn a_plain_owner_move_out_of_the_domain_is_not_recalled_by_the_vassal() {
    for threat in [false, true] {
        let (mut w, _, _, id) = soldier();
        if threat {
            w.spawn_kind(PlayerId(1), UnitKind::Knight, at(110, 92))
                .unwrap();
        }
        w.issue_move(id, at(150, 100)).unwrap();
        advance(&mut w, 600);
        assert_eq!(w.vassal_controller(id), None, "threat {threat}");
        assert!(
            w.unit(id).unwrap().position.x > at(130, 100).x,
            "threat {threat}: the soldier was walked back to the castle"
        );
    }
}

#[test]
fn a_loaded_vassal_leaves_the_soldier_his_owner_took_from_him() {
    let (mut saved, v, _, taken) = soldier();
    saved.issue_stop(PlayerId(0), taken).unwrap();
    let free = saved
        .spawn_kind(PlayerId(0), UnitKind::Knight, at(98, 102))
        .unwrap();
    saved
        .issue_stance(PlayerId(0), &[free], CombatStance::NoAttack)
        .unwrap();
    let snapshot = saved.snapshot([0; 32]).unwrap();
    let mut loaded = world();
    loaded
        .restore_snapshot(&snapshot, [0; 32], &|| false)
        .unwrap();
    advance(&mut loaded, 100);
    assert_eq!(loaded.vassal_controller(free), Some(v), "he still recruits");
    assert_eq!(loaded.vassal_controller(taken), None);
}

#[test]
fn a_truce_ends_the_guards_fight_without_removing_him_from_duty() {
    let (mut w, vassal, _, guard) = soldier();
    let (ours, theirs) = (PlayerId(0), PlayerId(1));
    w.insert_building(
        theirs,
        BuildingKind::TownCenter,
        TileRect::from_xywh(195, 190, 4, 4),
        true,
    )
    .unwrap();
    let enemy = w.spawn_kind(theirs, UnitKind::Knight, at(99, 100)).unwrap();
    w.issue_stance(theirs, &[enemy], CombatStance::NoAttack)
        .unwrap();
    w.economy.stewards.automatic = true;
    w.issue_attack(ours, guard, enemy).unwrap();
    w.economy.stewards.automatic = false;
    w.advance();
    assert_eq!(w.vassal_controller(guard), Some(vassal));
    assert_eq!(w.unit(guard).unwrap().attack_target, Some(enemy));
    let hp = w.unit(enemy).unwrap().hp;
    w.agree_truce(ours, theirs, 150).unwrap();
    assert_eq!(w.unit(guard).unwrap().attack_target, None);
    advance(&mut w, 100);
    assert_eq!(w.vassal_controller(guard), Some(vassal));
    assert_eq!(w.movement_failure(guard), None);
    assert_eq!(w.unit(enemy).unwrap().hp, hp);
}
