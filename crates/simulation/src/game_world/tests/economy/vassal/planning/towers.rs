use super::*;

#[test]
fn a_tower_with_no_placeable_spot_stays_a_deficit() {
    let config = aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(7)).unwrap();
    let mut w = GameWorld::new(config).unwrap();
    w.set_fog_disabled(true);
    w.place_town_center(PlayerId(0), TileCoord::new(64, 64))
        .unwrap();
    w.insert_building(
        PlayerId(0),
        BuildingKind::Castle,
        TileRect::from_xywh(90, 90, 4, 4),
        true,
    )
    .unwrap();
    // Every tile around the castle is refused: no tower can be placed.
    let refused: BTreeMap<TileCoord, u64> = (60..130)
        .flat_map(|y| (60..130).map(move |x| (TileCoord::new(x, y), u64::MAX)))
        .collect();
    let plan = sites(
        &w,
        TileCoord::new(92, 92),
        PlayerId(0),
        Age::Feudal,
        &refused,
        None,
        VassalSettings::default(),
    );
    assert_eq!(
        plan.iter()
            .filter(|s| s.kind == BuildingKind::WatchTower)
            .count(),
        3,
        "both castle towers and the Town Center's stay planned as deficits"
    );
}
