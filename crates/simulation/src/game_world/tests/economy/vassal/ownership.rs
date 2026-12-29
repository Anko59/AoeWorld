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
