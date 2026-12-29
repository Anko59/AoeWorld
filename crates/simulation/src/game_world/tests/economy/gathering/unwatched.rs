//! The probe rows of the scale roadmap (#1370 B0): what no person watches
//! stands still (row 3), and its economy stops too (row 4). A person plays
//! seat 1; seat 0's villager is watched only under a view.
use super::*;
use crate::HumanView;

#[test]
fn watching_a_commuter_starts_a_walk_that_reaches_the_goal_without_a_steward() {
    let mut w = world();
    let at = |x| WorldPosition::from_tile_center(TileCoord::new(x, 100)).unwrap();
    w.set_human_seats(&[PlayerId(1)]);
    let id = w.spawn_villager(PlayerId(0), at(80)).unwrap();
    w.issue_trip_move(id, at(100)).unwrap();
    let (due, end) = w.economy.commuting[&id];
    advance(&mut w, 2);
    w.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(75, 95, 32, 10),
        unit_zoom: true,
    }]);
    w.advance();
    assert_eq!(w.route_metrics.commute_fallbacks, 1);
    assert!(w.movement_order(id).is_some());
    let resumed = w.unit(id).unwrap().position;
    let searches = w.route_metrics.searches_started;
    advance(&mut w, 2);
    assert!(w.unit(id).unwrap().position.x > resumed.x);
    while w.tick.0 <= due && w.movement_order(id).is_some() {
        w.advance();
    }
    assert_eq!(w.unit(id).unwrap().position, end);
    assert!(w.movement_order(id).is_none());
    assert_eq!(w.route_metrics.searches_started, searches);
}
