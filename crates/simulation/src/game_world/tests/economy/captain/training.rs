//! A Captain trains only after the Train button, in the slider mix, and stops
//! at capacity until pressed again.
use super::*;

fn production(w: &mut GameWorld) -> (EntityId, EntityId) {
    let barracks = w
        .insert_building(
            PlayerId(0),
            BuildingKind::Barracks,
            aoe_core::TileRect::from_xywh(100, 80, 3, 3),
            true,
        )
        .unwrap();
    let range = w
        .insert_building(
            PlayerId(0),
            BuildingKind::ArcheryRange,
            aoe_core::TileRect::from_xywh(106, 80, 3, 3),
            true,
        )
        .unwrap();
    (barracks, range)
}

fn queued(w: &GameWorld, building: EntityId) -> Vec<UnitKind> {
    w.building(building)
        .unwrap()
        .production_queue
        .iter()
        .filter_map(|e| e.kind.unit())
        .collect()
}

#[test]
fn an_upgraded_recruit_keeps_its_captain_across_a_save() {
    let (mut w, _) = setup();
    let player = PlayerId(0);
    let (barracks, _) = production(&mut w);
    let captain = soldier(&mut w, UnitKind::Captain, 105, 100);
    w.issue_captain_mix(player, captain, [100, 0, 0, 0, 0])
        .unwrap();
    w.issue_captain_training(player, captain, true).unwrap();
    for _ in 0..3 {
        decide(&mut w);
    }
    assert_eq!(queued(&w, barracks), [UnitKind::Militia]);
    w.complete_research(player, crate::Tech::ManAtArms, &mut Vec::new());
    let check = |w: &GameWorld| {
        assert_eq!(queued(w, barracks), [UnitKind::ManAtArms]);
        let manager = &w.economy.captains;
        assert_eq!(manager.recruits.get(&barracks), Some(&captain));
        assert_eq!(
            manager.armies[&captain].pending.get(&barracks),
            Some(&UnitKind::ManAtArms)
        );
    };
    check(&w);
    let (restored, report) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, world());
    assert_eq!((report.units_lost, report.buildings_lost), (0, 0));
    check(&restored);
}

#[test]
fn one_paid_engineer_reserves_his_place_across_a_save_and_replaces_a_loss() {
    let (mut w, _) = setup();
    let player = PlayerId(0);
    let workshops = [100, 106].map(|x| {
        w.insert_building(
            player,
            BuildingKind::SiegeWorkshop,
            TileRect::from_xywh(x, 80, 4, 4),
            true,
        )
        .unwrap()
    });
    let barracks = w
        .insert_building(
            player,
            BuildingKind::Barracks,
            TileRect::from_xywh(112, 80, 3, 3),
            true,
        )
        .unwrap();
    let original = soldier(&mut w, UnitKind::Engineer, 103, 105);
    let captain = soldier(&mut w, UnitKind::Captain, 104, 104);
    assert_eq!(w.captain_controller(original), Some(captain));
    w.issue_captain_mix(player, captain, [100, 0, 0, 0, 0])
        .unwrap();
    w.issue_captain_training(player, captain, true).unwrap();
    decide(&mut w);
    assert!(workshops.iter().all(|&b| queued(&w, b).is_empty()));
    assert_eq!(queued(&w, barracks), [UnitKind::Militia]);
    w.issue_delete(player, &[original]).unwrap();
    decide(&mut w);
    let reserved = |w: &GameWorld| {
        let queued: Vec<_> = workshops.iter().flat_map(|&b| queued(w, b)).collect();
        assert_eq!(queued, [UnitKind::Engineer]);
        assert_eq!(w.captain_status(captain).unwrap().queued, 2);
    };
    reserved(&w);
    let (mut w, report) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, world());
    assert_eq!((report.units_lost, report.buildings_lost), (0, 0));
    reserved(&w);
    let spare = soldier(&mut w, UnitKind::Engineer, 100, 101);
    w.issue_captain_pacify(player, captain, at(120, 105))
        .unwrap();
    assert_eq!(w.captain_controller(spare), None);
    w.issue_captain_training(player, captain, false).unwrap();
    advance(&mut w, 700);
    let army = w.captain_status(captain).unwrap();
    assert_eq!(army.counts, [1, 0, 0, 0, 0]);
    assert_eq!(army.army_size, 2);
    let replacement = army
        .companies
        .iter()
        .flatten()
        .find(|c| c.kind == crate::CompanyKind::Engineers)
        .unwrap();
    assert_ne!(replacement.leader, spare);
    assert_eq!(w.captain_controller(replacement.leader), Some(captain));
    assert_eq!(army.queued, 0);
}

#[test]
fn a_full_fighting_roster_can_buy_one_engineer_and_release_a_cancelled_place() {
    let (mut w, _) = setup();
    let player = PlayerId(0);
    let workshop = w
        .insert_building(
            player,
            BuildingKind::SiegeWorkshop,
            TileRect::from_xywh(100, 80, 4, 4),
            true,
        )
        .unwrap();
    for n in 0..50 {
        soldier(&mut w, UnitKind::BatteringRam, 100 + n % 10, 100 + n / 10);
    }
    let captain = soldier(&mut w, UnitKind::Captain, 105, 107);
    assert_eq!(
        w.captain_status(captain)
            .unwrap()
            .companies
            .iter()
            .flatten()
            .count(),
        10
    );
    w.issue_captain_training(player, captain, true).unwrap();
    decide(&mut w);
    assert_eq!(queued(&w, workshop), [UnitKind::Engineer]);
    decide(&mut w);
    assert!(!w.captain_status(captain).unwrap().training);
    w.cancel_production_head_for_test(player, workshop).unwrap();
    decide(&mut w);
    assert!(queued(&w, workshop).is_empty());
    let free = soldier(&mut w, UnitKind::Engineer, 100, 105);
    w.issue_captain_pacify(player, captain, at(120, 105))
        .unwrap();
    assert_eq!(w.captain_controller(free), Some(captain));
    assert_eq!(w.captain_status(captain).unwrap().army_size, 51);
}

#[test]
fn a_captains_paid_recruit_does_not_march_to_the_barracks_flag() {
    let (mut w, _) = setup();
    let player = PlayerId(0);
    w.set_human_seats(&[player]);
    check_paid_recruit(&mut w, BuildingKind::Barracks, UnitKind::Militia);
}

#[test]
fn a_captains_paid_engineer_does_not_march_to_the_workshop_flag() {
    let (mut w, _) = setup();
    w.set_human_seats(&[PlayerId(0)]);
    check_paid_recruit(&mut w, BuildingKind::SiegeWorkshop, UnitKind::Engineer);
}

fn check_paid_recruit(w: &mut GameWorld, site: BuildingKind, kind: UnitKind) {
    let player = PlayerId(0);
    let building = if site == BuildingKind::Barracks {
        production(w).0
    } else {
        w.insert_building(player, site, TileRect::from_xywh(100, 80, 4, 4), true)
            .unwrap()
    };
    let flag = at(160, 160);
    w.issue_set_rally(player, building, crate::RallyTarget::Ground(flag))
        .unwrap();
    let captain = soldier(w, UnitKind::Captain, 105, 100);
    w.issue_captain_mix(player, captain, [100, 0, 0, 0, 0])
        .unwrap();
    w.issue_captain_training(player, captain, true).unwrap();
    decide(w);
    assert_eq!(queued(w, building), [kind]);
    w.issue_captain_training(player, captain, false).unwrap();
    for _ in 0..1500 {
        w.advance();
        if let Some(man) = w.units().find(|u| u.kind == kind) {
            assert_eq!(w.captain_controller(man.id), Some(captain));
            assert_eq!(w.vassal_controller(man.id), None);
            assert_ne!(w.movement_goal(man.id), Some(flag));
            assert_ne!(man.stance, aoe_core::CombatStance::StandGround);
            return;
        }
    }
    panic!("the paid recruit never left the {site:?}");
}
