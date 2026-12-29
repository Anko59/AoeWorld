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
