//! Captain ownership and paid recruitment survive a save.
use super::*;

#[test]
fn a_wounded_soldier_keeps_identity_and_health_through_resume_and_deployment() {
    let (mut saved, start) = flat();
    let at = TileCoord::new(start.x + 6, start.y + 6);
    let head = saved
        .spawn_militia(PlayerId(0), WorldPosition::from_tile_center(at).unwrap())
        .unwrap();
    saved.ranks.size = 10;
    saved.enlist(head, 9).unwrap();
    saved.ranks.wound(head, 2, 7, false);
    let wounded = saved.ranks.get(head)[2].id;
    let hp = saved.unit(head).unwrap().max_hp - 7;
    saved.combat.hp_quarters[wounded.0 as usize] = 2;
    let snapshot = saved.snapshot([0; 32]).unwrap();
    assert_eq!(snapshot.all_unit_count(), 10);
    let (mut restored, report) = roundtrip(&saved, flat().0);
    assert_eq!((report.units, report.units_lost), (10, 0));
    assert_eq!(restored.ranks.get(head), saved.ranks.get(head));
    restored.deploy_file(head);
    assert_eq!(restored.unit(wounded).unwrap().hp, hp);
    assert_eq!(restored.combat.hp_quarters[wounded.0 as usize], 2);
    assert_eq!(restored.unit_count(), 10);
}

#[test]
fn a_captain_keeps_each_company_place_while_a_saved_file_is_still_closed() {
    let (mut saved, start) = flat();
    let owner = PlayerId(0);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(start.x + x, start.y + 6)).unwrap();
    let captain = saved
        .spawn_kind(owner, crate::UnitKind::Captain, at(9))
        .unwrap();
    let head = saved.spawn_militia(owner, at(6)).unwrap();
    saved.claim_captain_unit(captain, saved.unit(head).unwrap());
    saved.ranks.size = 10;
    saved.enlist(head, 3).unwrap();
    let members = saved.ranks.get(head).to_vec();
    for soldier in &members {
        saved.claim_captain_unit(captain, soldier.project(saved.unit(head).unwrap()));
    }
    let (mut restored, report) = roundtrip(&saved, flat().0);
    assert_eq!((report.units, report.units_lost), (5, 0));
    assert_eq!(restored.units().len(), 2);
    let before = restored.captain_status(captain).unwrap();
    assert_eq!(before.army_size, 4);
    assert_eq!(before.counts, [4, 0, 0, 0, 0]);
    for soldier in &members {
        assert_eq!(restored.captain_controller(soldier.id), Some(captain));
    }
    restored.deploy_file(head);
    let after = restored.captain_status(captain).unwrap();
    assert_eq!(after.army_size, 4);
    assert_eq!(after.counts, before.counts);
    assert_eq!(restored.units().len(), 5);
}

#[test]
fn active_auto_scout_keeps_exploring_after_save_and_load() {
    let (mut saved, start) = flat();
    let player = PlayerId(0);
    let at = |dx| {
        aoe_core::WorldPosition::from_tile_center(TileCoord::new(start.x + dx, start.y)).unwrap()
    };
    let scout = saved
        .spawn_kind(player, crate::UnitKind::Scout, at(6))
        .unwrap();
    let idle = saved
        .spawn_kind(player, crate::UnitKind::Scout, at(9))
        .unwrap();
    saved.issue_auto_scout(player, scout, true).unwrap();
    for _ in 0..64 {
        if saved.movement_goal(scout).is_some() {
            break;
        }
        saved.advance();
    }
    assert!(saved.movement_goal(scout).is_some());

    let (mut restored, report) = roundtrip(&saved, flat().0);
    assert_eq!(report.units_lost, 0);
    assert!(restored.unit(scout).unwrap().auto_scout);
    assert!(!restored.unit(idle).unwrap().auto_scout);
    let origin = restored.unit(scout).unwrap().position;
    for _ in 0..256 {
        restored.advance();
    }
    assert_ne!(restored.unit(scout).unwrap().position, origin);
    assert!(restored.unit(scout).unwrap().auto_scout);
    assert_eq!(restored.unit(idle).unwrap().position, at(9));
}

#[test]
fn one_soldier_cannot_occupy_two_places_in_the_same_save() {
    use crate::game_world::snapshot::Management;
    let (mut saved, start) = flat();
    let at = TileCoord::new(start.x + 6, start.y + 6);
    let head = saved
        .spawn_militia(PlayerId(0), WorldPosition::from_tile_center(at).unwrap())
        .unwrap();
    saved.ranks.size = 10;
    saved.enlist(head, 2).unwrap();
    let mut snapshot = saved.snapshot([0; 32]).unwrap();
    let Some(Management::Ranks { soldiers, .. }) = &mut snapshot.units[0].management else {
        panic!("soldiers missing from save");
    };
    soldiers[1].id = soldiers[0].id;
    let mut empty = flat().0;
    assert!(matches!(
        empty.restore_snapshot(&snapshot, [0; 32], &|| false),
        Err(SnapshotError::Soldiers)
    ));
}
