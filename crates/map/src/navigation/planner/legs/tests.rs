//! A leg ends at the first closed tile `ROUTE_LEG_PROGRESS_TILES` nearer the
//! destination, unless the portal route is still being found (#1936).
use super::*;
use crate::DEFAULT_HIERARCHY_EXPANSIONS;

fn planner() -> RoutePlanner {
    RoutePlanner::new(TileCoord::new(0, 10), TileCoord::new(200, 10), 65_536)
}

#[test]
fn a_leg_ends_at_the_progress_tile_when_no_portal_route_is_pending() {
    let mut planner = planner();
    let nearer = TileCoord::new(ROUTE_LEG_PROGRESS_TILES as i32, 10);
    assert_eq!(planner.leg_end(nearer), Some(nearer));
}

#[test]
fn the_progress_tile_is_no_leg_end_while_the_portal_route_is_pending() {
    // The tile 48 tiles nearer can be the end of a bay: the unit would walk
    // in and back out (a real-map order walked 1.7 times the cheapest path).
    let mut planner = planner();
    planner.hierarchy = Some(crate::navigation::hierarchy::Search::new(
        planner.leg_origin,
        planner.destination,
        DEFAULT_HIERARCHY_EXPANSIONS,
    ));
    let nearer = TileCoord::new(ROUTE_LEG_PROGRESS_TILES as i32 + 4, 10);
    assert_eq!(planner.leg_end(nearer), None);
    // The leg still ends at the destination, and at the best tile once its
    // work is spent, so a pending proof never keeps the unit waiting for ever.
    assert_eq!(
        planner.leg_end(planner.destination),
        Some(planner.destination)
    );
    planner.leg_work = ROUTE_LEG_COMMIT_WORK;
    assert_eq!(planner.leg_end(nearer), Some(nearer));
}
