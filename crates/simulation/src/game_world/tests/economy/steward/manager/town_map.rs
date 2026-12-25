use super::super::*;
use super::active;

/// A villager spawned at a tile, idle.
fn villager_at(w: &mut GameWorld, x: i32, y: i32) -> EntityId {
    w.spawn_villager(
        PlayerId(0),
        WorldPosition::from_tile_center(TileCoord::new(x, y)).unwrap(),
    )
    .unwrap()
}

#[test]
fn the_map_of_the_towns_is_kept_until_a_town_appears_or_goes() {
    let (mut w, _, first) = active();
    for y in 0..w.config().height_tiles {
        w.insert_building(
            PlayerId(0),
            BuildingKind::StoneWall,
            TileRect::from_xywh(50, y, 1, 1),
            true,
        )
        .unwrap();
    }
    let _stray = villager_at(&mut w, 10, 10);
    let minute = 61 * w.config().tick_hz;
    advance(&mut w, 2 * minute);
    let counts = w.counters();
    assert!(counts["stray_searches"] > 1);
    assert_eq!(counts["town_maps"], 1);
    let town_center = w
        .insert_building(
            PlayerId(0),
            BuildingKind::TownCenter,
            TileRect::from_xywh(150, 90, 4, 4),
            true,
        )
        .unwrap();
    let second = trained(&mut w, town_center);
    w.issue_garrison(PlayerId(0), second, town_center).unwrap();
    advance(&mut w, minute);
    let maps = w.counters()["town_maps"];
    assert!(maps > 1, "a new town is not on the old map");
    w.forget_steward(first);
    advance(&mut w, minute);
    assert!(
        w.counters()["town_maps"] > maps,
        "a town gone is still on the map"
    );
}
