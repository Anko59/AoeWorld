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

#[test]
fn towers_are_chosen_by_id_across_upgrades_and_private_foundations() {
    let config = aoe_core::WorldConfig::new(256, 256, aoe_core::Seed(7)).unwrap();
    let mut w = GameWorld::new(config).unwrap();
    let player = PlayerId(0);
    let at = TileCoord::new(80, 80);
    let rect = |x| TileRect::from_xywh(x, 80, 2, 2);
    let planned = w
        .insert_building(player, BuildingKind::WatchTower, rect(82), false)
        .unwrap();
    let keep = w
        .insert_building(player, BuildingKind::Keep, rect(78), true)
        .unwrap();
    let guard = w
        .insert_building(player, BuildingKind::GuardTower, rect(80), true)
        .unwrap();
    let towers = standing_towers(&w, player, &BTreeMap::new(), None);
    assert_eq!(towers(at, 2), Some((planned, rect(82).min)));
    assert_eq!(towers(at, 1), Some((guard, at)));

    // Refusal matters only before completion. A public building on top
    // of our private plan hides it even without a refusal.
    let refused = BTreeMap::from([(rect(78).min, 1), (rect(82).min, 1)]);
    let towers = standing_towers(&w, player, &refused, None);
    assert_eq!(towers(at, 2), Some((keep, rect(78).min)));
    w.insert_building(PlayerId(1), BuildingKind::House, rect(82), true)
        .unwrap();
    let towers = standing_towers(&w, player, &BTreeMap::new(), None);
    assert_eq!(towers(at, 2), Some((keep, rect(78).min)));
}
