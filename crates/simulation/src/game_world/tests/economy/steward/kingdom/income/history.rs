//! Bucket timing affects future allocation even when current income is equal.
use super::*;
fn empty_household() -> GameWorld {
    let mut w = world();
    w.insert_building(
        PlayerId(0),
        BuildingKind::House,
        aoe_core::TileRect::from_xywh(20, 20, 2, 2),
        true,
    )
    .unwrap();
    reserves(&mut w, 0, 0, 0, 0);
    w
}

#[test]
fn unit_census_keeps_building_garrisons_without_double_counting() {
    let mut w = empty_household();
    let owner = PlayerId(0);
    let center = w
        .insert_building(
            owner,
            BuildingKind::TownCenter,
            aoe_core::TileRect::from_xywh(40, 40, 4, 4),
            true,
        )
        .unwrap();
    let soldier = w
        .spawn_militia(
            owner,
            aoe_core::WorldPosition::from_tile_center(aoe_core::TileCoord::new(39, 41)).unwrap(),
        )
        .unwrap();
    let before = w.unit_census();
    w.issue_garrison(owner, soldier, center).unwrap();
    advance(&mut w, 5);
    assert!(w.unit(soldier).is_none());
    assert_eq!(w.unit_census(), before);
    w.upgrade_units(
        owner,
        crate::UnitKind::Militia,
        crate::UnitKind::ManAtArms,
        &mut Vec::new(),
    );
    let upgraded = w.unit_census();
    assert_eq!(upgraded[&owner][crate::UnitKind::Militia as usize], 0);
    assert_eq!(upgraded[&owner][crate::UnitKind::ManAtArms as usize], 1);
    w.issue_ungarrison(owner, center, None).unwrap();
    assert_eq!(w.unit_census(), upgraded);
    assert_eq!(w.unit_census_rebuilds(), 1);
}
