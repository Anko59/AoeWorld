use super::*;
use aoe_core::{Seed, WorldConfig};

fn compare_towns(w: &GameWorld) {
    for player in [PlayerId(0), PlayerId(1), PlayerId(2)] {
        for x in (4..256).step_by(9) {
            let at = TileCoord::new(x, 100);
            let target = w
                .players()
                .filter(|p| p.player != player)
                .flat_map(|p| w.player_buildings_of(p.player, BuildingKind::TownCenter))
                .filter(|b| b.hp > 0)
                .map(|b| center_of(b.footprint))
                .min_by_key(|c| ((c.x - x).pow(2) + (c.y - at.y).pow(2), c.y, c.x))
                .unwrap_or(TileCoord::new(128, 128));
            let expected = match (target.x - x, target.y - at.y) {
                (0, 0) => (0, 1),
                v => v,
            };
            assert_eq!(threat_vector(w, at, player, None), expected);
        }
    }
}

#[test]
fn closest_foreign_town_matches_all_realms_across_site_changes() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(7)).unwrap()).unwrap();
    let (a, b, c) = (PlayerId(0), PlayerId(1), PlayerId(2));
    let at = TileCoord::new(100, 100);
    let mut add = |player, x, y, complete| {
        w.insert_building(
            player,
            BuildingKind::TownCenter,
            TileRect::from_xywh(x - 2, y - 2, 4, 4),
            complete,
        )
        .unwrap()
    };
    add(a, 100, 100, true);
    add(b, 120, 100, true);
    let west = add(c, 80, 100, true);
    let north = add(b, 100, 80, false);
    compare_towns(&w);
    assert_eq!(threat_vector(&w, at, a, None), (0, -20));
    w.remove_building(north);
    compare_towns(&w);
    assert_eq!(threat_vector(&w, at, a, None), (-20, 0));
    w.building_mut(west).unwrap().hp = 0;
    assert_eq!(threat_vector(&w, at, a, None), (20, 0));
    w.remove_building(west);
    w.transfer_conquered_buildings(b, a);
    compare_towns(&w);
    assert_eq!(threat_vector(&w, at, a, None), (28, 28));
    assert_eq!(threat_vector(&w, at, a, Some(at)), (0, 1));
}
