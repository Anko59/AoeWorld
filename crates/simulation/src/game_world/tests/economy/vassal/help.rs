//! A Vassal under fire from a building calls its soldiers and Generals.
use super::*;

#[test]
fn vassal_calls_for_help_when_an_enemy_tower_attacks_its_territory() {
    let (mut w, v, _) = setup();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let soldier = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(106, 92))
        .unwrap();
    w.issue_stance(PlayerId(0), &[soldier], aoe_core::CombatStance::StandGround)
        .unwrap();
    let general = w
        .spawn_kind(PlayerId(0), UnitKind::General, at(118, 92))
        .unwrap();
    let tower = w
        .insert_building(
            PlayerId(1),
            BuildingKind::WatchTower,
            TileRect::from_xywh(110, 92, 1, 1),
            true,
        )
        .unwrap();
    w.issue_attack(PlayerId(1), tower, soldier).unwrap();
    advance(&mut w, 40);
    assert!(w.unit(soldier).unwrap().last_hit.is_some());
    assert!(w.vassal_status(v).unwrap().alert);
    assert_eq!(w.vassal_status(v).unwrap().responding, 1);
    assert!(w.economy.generals.armies[&general].destination.is_some());
}

#[test]
fn distant_castle_calls_a_live_roll_and_recruits_the_new_guard() {
    let (mut w, v, castle) = setup();
    w.set_human_seats(&[PlayerId(2)]);
    w.deactivate_vassal(v);
    w.activate_vassal(v, castle);
    let guard = w
        .spawn_kind(
            PlayerId(0),
            UnitKind::Militia,
            WorldPosition::from_tile_center(TileCoord::new(100, 92)).unwrap(),
        )
        .unwrap();
    advance(&mut w, 24);
    assert_eq!(w.vassal_controller(guard), Some(v));
    assert!(w.route_metrics.castle_rolls > 0);
    assert!(!w.tracks_castle_steps());
}

#[test]
fn raiders_are_picked_over_herds_and_the_owner_is_told() {
    let (mut w, v, _) = setup();
    let at = |x, y| WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap();
    let soldier = w
        .spawn_kind(PlayerId(0), UnitKind::Militia, at(100, 92))
        .unwrap();
    // A sheep has the lower id: it must not stand for the raid.
    w.spawn_animal(crate::AnimalKind::Sheep, at(100, 96))
        .unwrap();
    w.insert_building(
        PlayerId(1),
        BuildingKind::House,
        TileRect::from_xywh(30, 30, 2, 2),
        true,
    )
    .unwrap();
    let raider = w
        .spawn_kind(PlayerId(1), UnitKind::Militia, at(104, 92))
        .unwrap();
    advance(&mut w, 60);
    assert!(w.vassal_status(v).unwrap().alert);
    assert!(
        w.unit(soldier)
            .is_some_and(|u| u.attack_target == Some(raider) || u.last_hit.is_some())
            || w.unit(raider).is_none_or(|u| u.hp < u.max_hp)
    );
    assert!(w.hierarchy_alerts(PlayerId(0)).is_some_and(|log| {
        log.iter()
            .any(|alert| alert.role == Some(aoe_core::AlertRole::Vassal))
    }));
}
