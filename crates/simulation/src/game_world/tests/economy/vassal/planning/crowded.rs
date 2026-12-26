use super::*;

#[test]
fn withdrawing_a_crossing_keeps_the_other_candidates_at_their_original_indices() {
    let (mut w, v, _, _) = pending_domain();
    let p = PlayerId(0);
    let bridge = Site {
        end: Some(TileCoord::new(115, 91)),
        ..Site::new(BuildingKind::Bridge, TileCoord::new(110, 91), 1)
    };
    w.insert_building(
        p,
        BuildingKind::Bridge,
        TileRect::from_xywh(110, 94, 6, 1),
        false,
    )
    .unwrap();
    let wall = Site::new(BuildingKind::PalisadeWall, TileCoord::new(97, 98), 1);
    let road = Site::new(BuildingKind::Road, TileCoord::new(109, 91), 1);
    let d = w.economy.vassals.domains.get_mut(&v).unwrap();
    d.pending = None;
    d.plan = vec![bridge, wall, road];
    let reused = w.route_metrics.bridges_reused;
    w.vassal_develop(v, None);
    assert_eq!(w.route_metrics.bridges_reused, reused + 1);
    assert!(w.building_at_for(p, wall.tile).is_some());
    assert!(w.building_at_for(p, road.tile).is_none());
    let d = &w.economy.vassals.domains[&v];
    assert_eq!(d.plan.len(), 1);
    assert_eq!(d.plan[0].tile, wall.tile);
    assert_eq!(d.cursor, 2);
}
