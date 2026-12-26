use super::*;
use aoe_core::{Seed, WorldConfig};

#[test]
fn road_holders_follow_castles_immediately_across_a_conquest() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(27)).unwrap()).unwrap();
    let (a, b) = (PlayerId(0), PlayerId(1));
    let mut seat = |p, x| {
        let castle = w
            .insert_building(
                p,
                BuildingKind::Castle,
                TileRect::from_xywh(x, 100, 4, 4),
                true,
            )
            .unwrap();
        let pos = WorldPosition::from_tile_center(TileCoord::new(x - 1, 101)).unwrap();
        let v = w.spawn_kind(p, UnitKind::Vassal, pos).unwrap();
        w.issue_garrison(p, v, castle).unwrap();
        v
    };
    let first = seat(a, 40);
    let second = seat(b, 80);
    w.advance();
    w.advance();
    let at = TileCoord::new(42, 102);
    let holder = |w: &GameWorld, p| w.road_works(p, at).unwrap().holder;
    assert_eq!(holder(&w, a), Some(first));
    assert_eq!(holder(&w, b), Some(second));
    w.transfer_conquered_buildings(a, b);
    assert_eq!(holder(&w, a), None);
    assert_eq!(holder(&w, b), Some(first));
    for player in [a, b] {
        let owned: Vec<_> = w.vassals_of(player).map(|(id, _)| id).collect();
        let all: Vec<_> = w
            .economy
            .vassals
            .domains
            .iter()
            .filter_map(|(&id, d)| (d.player == player).then_some(id))
            .collect();
        assert_eq!(owned, all);
    }
}
