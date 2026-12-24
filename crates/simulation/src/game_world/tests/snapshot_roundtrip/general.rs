//! General ownership and paid recruitment survive a save.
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
fn a_general_keeps_each_squad_place_while_a_saved_file_is_still_closed() {
    let (mut saved, start) = flat();
    let owner = PlayerId(0);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(start.x + x, start.y + 6)).unwrap();
    let general = saved
        .spawn_kind(owner, crate::UnitKind::General, at(9))
        .unwrap();
    let head = saved.spawn_militia(owner, at(6)).unwrap();
    saved.claim_general_unit(general, saved.unit(head).unwrap());
    saved.ranks.size = 10;
    saved.enlist(head, 3).unwrap();
    let members = saved.ranks.get(head).to_vec();
    for soldier in &members {
        saved.claim_general_unit(general, soldier.project(saved.unit(head).unwrap()));
    }
    let (mut restored, report) = roundtrip(&saved, flat().0);
    assert_eq!((report.units, report.units_lost), (5, 0));
    assert_eq!(restored.units().len(), 2);
    let before = restored.general_status(general).unwrap();
    assert_eq!(before.army_size, 4);
    assert_eq!(before.counts, [4, 0, 0, 0, 0]);
    for soldier in &members {
        assert_eq!(restored.general_controller(soldier.id), Some(general));
    }
    restored.deploy_file(head);
    let after = restored.general_status(general).unwrap();
    assert_eq!(after.army_size, 4);
    assert_eq!(after.counts, before.counts);
    assert_eq!(restored.units().len(), 5);
}

#[test]
fn ordering_a_closed_file_frees_every_place_and_keeps_each_soldier_detached() {
    let (mut saved, start) = flat();
    let us = PlayerId(0);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(start.x + x, start.y + 6)).unwrap();
    let commander = saved
        .spawn_kind(us, crate::UnitKind::General, at(9))
        .unwrap();
    let head = saved.spawn_militia(us, at(6)).unwrap();
    saved.claim_general_unit(commander, saved.unit(head).unwrap());
    saved.ranks.size = 10;
    saved.enlist(head, 3).unwrap();
    let (mut w, _) = roundtrip(&saved, flat().0);
    let followers = w.ranks.get(head).to_vec();
    assert_eq!(w.general_status(commander).unwrap().army_size, 4);
    w.general_player_order(us, &[commander, head], None);
    assert_eq!(w.general_status(commander).unwrap().army_size, 4);
    w.general_player_order(us, &[head], None);
    assert_eq!(w.general_status(commander).unwrap().army_size, 0);
    assert_eq!(w.ranks.count(head), 3);
    for soldier in &followers {
        assert_eq!(w.general_controller(soldier.id), None);
    }
    let (mut restored, _) = roundtrip(&w, flat().0);
    for game in [&mut w, &mut restored] {
        game.deploy_file(head);
        assert_eq!(game.general_detached_count(), 4);
        let next = game
            .spawn_kind(us, crate::UnitKind::General, at(12))
            .unwrap();
        assert_eq!(game.general_status(next).unwrap().army_size, 0);
        for soldier in &followers {
            assert_eq!(game.general_controller(soldier.id), None);
        }
    }
}

#[test]
fn recruiting_a_free_file_counts_the_whole_group_before_the_next_save() {
    let (mut w, start) = flat();
    let us = PlayerId(0);
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(start.x + x, start.y + 6)).unwrap();
    let head = w.spawn_militia(us, at(6)).unwrap();
    w.ranks.size = 10;
    w.enlist(head, 3).unwrap();
    let commander = w.spawn_kind(us, crate::UnitKind::General, at(9)).unwrap();
    let before = w.general_status(commander).unwrap();
    assert_eq!(before.army_size, 4);
    assert_eq!(before.counts, [4, 0, 0, 0, 0]);
    let (restored, _) = roundtrip(&w, flat().0);
    assert_eq!(restored.general_status(commander).unwrap().army_size, 4);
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

/// The offline upgrade reads a snapshot 82 save under the current types. The
/// site it wrote for a worker must be the same bytes today, or none.
#[test]
fn a_worker_of_snapshot_82_keeps_its_site() {
    use crate::game_world::snapshot::SavedWork;
    let farm: Option<(u64, Option<EntityId>)> = Some((7, Some(EntityId(9))));
    for old in [farm, Some((300, None)), None] {
        let bytes = postcard::to_allocvec(&old).unwrap();
        let work: SavedWork = postcard::from_bytes(&bytes).unwrap();
        assert_eq!(work.site(), old);
        assert_eq!(postcard::to_allocvec(&work).unwrap(), bytes);
    }
}
