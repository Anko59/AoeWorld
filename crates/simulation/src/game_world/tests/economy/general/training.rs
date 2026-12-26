//! A General trains only after the Train button, in the slider mix, and stops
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
fn general_training_completion_keeps_a_sheltered_commanders_recruit() {
    let (mut w, castle) = setup();
    let (barracks, _) = production(&mut w);
    let general = soldier(&mut w, UnitKind::General, 95, 95);
    w.issue_general_mix(PlayerId(0), general, [100, 0, 0, 0, 0])
        .unwrap();
    w.issue_general_training(PlayerId(0), general, true)
        .unwrap();
    for _ in 0..3 {
        decide(&mut w);
    }
    assert!(w.economy.generals.recruits.contains_key(&barracks));
    w.issue_general_training(PlayerId(0), general, false)
        .unwrap();
    w.issue_garrison(PlayerId(0), general, castle).unwrap();
    advance(&mut w, 1000);
    assert!(
        w.building(castle)
            .unwrap()
            .garrison
            .iter()
            .any(|g| g.unit.id == general)
    );
    let recruit = w
        .units()
        .find(|u| u.kind == UnitKind::Militia)
        .expect("paid recruit finishes");
    assert_eq!(w.general_controller(recruit.id), Some(general));
}

#[test]
fn distant_barracks_cannot_permanently_hide_nearby_training() {
    let (mut w, _) = setup();
    for n in 0..25 {
        w.insert_building(
            PlayerId(0),
            BuildingKind::Barracks,
            aoe_core::TileRect::from_xywh(10 + n % 8 * 4, 10 + n / 8 * 4, 3, 3),
            true,
        )
        .unwrap();
    }
    let (near, _) = production(&mut w);
    let g = soldier(&mut w, UnitKind::General, 105, 100);
    w.issue_general_mix(PlayerId(0), g, [100, 0, 0, 0, 0])
        .unwrap();
    w.issue_general_training(PlayerId(0), g, true).unwrap();
    for _ in 0..3 {
        decide(&mut w);
        assert!(w.general_work().building_visits <= 625 + 128);
    }
    assert!(
        !queued(&w, near).is_empty(),
        "nearby Barracks is eventually visited"
    );
}

#[test]
fn production_scan_progress_is_hashed_and_replayed() {
    let prepare = || {
        let (mut w, _) = setup();
        production(&mut w);
        let g = soldier(&mut w, UnitKind::General, 105, 100);
        w.issue_general_training(PlayerId(0), g, true).unwrap();
        (w, g)
    };
    let (mut a, g) = prepare();
    let (mut b, _) = prepare();
    let initial = a.canonical_hash();
    a.economy
        .generals
        .armies
        .get_mut(&g)
        .unwrap()
        .production_scan[0] = 1;
    assert_ne!(a.canonical_hash(), initial);
    a.economy
        .generals
        .armies
        .get_mut(&g)
        .unwrap()
        .production_scan[0] = 0;
    for _ in 0..6 {
        decide(&mut a);
        decide(&mut b);
        assert_eq!(a.canonical_hash(), b.canonical_hash());
        assert_eq!(a.general_work(), b.general_work());
    }
}

#[test]
fn slider_orders_are_owner_and_range_checked() {
    let (mut w, _) = setup();
    let g = soldier(&mut w, UnitKind::General, 105, 100);
    let m = soldier(&mut w, UnitKind::Militia, 101, 101);
    assert!(w.issue_general_mix(PlayerId(1), g, [1; 5]).is_err());
    assert!(
        w.issue_general_mix(PlayerId(0), g, [101, 0, 0, 0, 0])
            .is_err()
    );
    assert!(w.issue_general_mix(PlayerId(0), m, [1; 5]).is_err());
    assert!(w.issue_general_training(PlayerId(1), g, true).is_err());
    assert!(w.issue_general_training(PlayerId(0), m, true).is_err());
}

#[test]
fn an_upgraded_recruit_keeps_its_general_across_a_save() {
    let (mut w, _) = setup();
    let player = PlayerId(0);
    let (barracks, _) = production(&mut w);
    let general = soldier(&mut w, UnitKind::General, 105, 100);
    w.issue_general_mix(player, general, [100, 0, 0, 0, 0])
        .unwrap();
    w.issue_general_training(player, general, true).unwrap();
    for _ in 0..3 {
        decide(&mut w);
    }
    assert_eq!(queued(&w, barracks), [UnitKind::Militia]);
    w.complete_research(player, crate::Tech::ManAtArms, &mut Vec::new());
    let check = |w: &GameWorld| {
        assert_eq!(queued(w, barracks), [UnitKind::ManAtArms]);
        let manager = &w.economy.generals;
        assert_eq!(manager.recruits.get(&barracks), Some(&general));
        assert_eq!(
            manager.armies[&general].pending.get(&barracks),
            Some(&UnitKind::ManAtArms)
        );
    };
    check(&w);
    let (restored, report) = crate::game_world::tests::snapshot_roundtrip::roundtrip(&w, world());
    assert_eq!((report.units_lost, report.buildings_lost), (0, 0));
    check(&restored);
}
