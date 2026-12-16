use super::*;

#[test]
fn forest_is_filled_then_split_once_per_row_by_nearest_seat() {
    let mut world = build("general-forest").world;
    let player = PlayerId(0);
    let forest = TileRect::from_xywh(29, 130, 35, 14);
    crate::game_world::terrain_fixtures::trees(&mut world, forest);
    for vassal in [false, true] {
        for (id, x) in [(EntityId(20), 22), (EntityId(10), 66)] {
            let cache = &mut world.economy.walking;
            let group = if vassal {
                &mut cache.vassals
            } else {
                &mut cache.stewards
            };
            group.set(player, id, Some(TileRect::from_xywh(x, 134, 4, 4)));
            let before = world.counters()["office_outline_tiles"];
            let zones: BTreeMap<_, _> = world.office_zones(player, vassal).collect();
            let evaluated = world.counters()["office_outline_tiles"];
            assert!(evaluated > before);
            assert_eq!(world.office_zones(player, vassal).count(), zones.len());
            assert_eq!(world.counters()["office_outline_tiles"], evaluated);
            for tile in field::tiles(forest) {
                let west = id == EntityId(20) || tile.x < 46;
                assert_eq!(includes(&zones[&EntityId(20)], tile), west, "{tile:?}");
                if id == EntityId(10) {
                    assert_eq!(includes(&zones[&id], tile), !west, "{tile:?}");
                }
            }
        }
    }
}
