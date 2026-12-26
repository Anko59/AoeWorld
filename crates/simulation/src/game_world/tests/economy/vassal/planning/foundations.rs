use super::*;
use aoe_core::{Seed, WorldConfig};

#[test]
fn unfinished_roads_follow_building_id_across_cells_and_owners() {
    let mut w = GameWorld::new(WorldConfig::new(256, 256, Seed(17)).unwrap()).unwrap();
    let p = PlayerId(0);
    let castle = TileRect::from_xywh(100, 100, 4, 4);
    w.insert_building(p, BuildingKind::Castle, castle, true)
        .unwrap();
    for (owner, x, complete) in [
        (p, 151, false),
        (p, 47, true),
        (PlayerId(1), 64, false),
        (p, 25, false),
        (p, 212, false),
        (p, 115, false),
    ] {
        w.insert_building(
            owner,
            BuildingKind::Road,
            TileRect::from_xywh(x, 100, 1, 1),
            complete,
        )
        .unwrap();
    }
    w.insert_building(
        p,
        BuildingKind::House,
        TileRect::from_xywh(80, 80, 2, 2),
        false,
    )
    .unwrap();
    let center = center_of(castle);
    let planner = Planner::new(&w, center, p, &[], 50).unwrap();
    let mut expected: Vec<_> = w
        .player_buildings_of(p, BuildingKind::Road)
        .filter(|b| !b.is_complete() && (b.footprint.min.x - center.x).abs() <= VASSAL_RADIUS)
        .map(|b| (b.id, b.footprint.min))
        .collect();
    expected.sort_unstable();
    assert_eq!(expected.len(), 3);
    let ordered: Vec<_> = expected
        .into_iter()
        .map(|(_, t)| (t, TIER_ROAD, true))
        .collect();
    assert_eq!(planner.tail, ordered);
}
