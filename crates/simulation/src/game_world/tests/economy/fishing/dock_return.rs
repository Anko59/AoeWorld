//! A loaded ship whose route to a Dock fails gives up that whole Dock, not
//! one perimeter tile: on the owner's Asia game one returning ship searched
//! 12 tiles of two Docks in turn, each to the search limit (about 3M nodes a
//! search, 38M in 600 ticks).
use super::steward::{boat_near, domain, fish_near};
use super::*;

#[test]
fn a_ship_whose_route_to_a_dock_fails_does_not_try_its_next_tile() {
    let mut w = coast();
    let shore = site(&w);
    let (town_center, _king) = domain(&mut w, shore);
    let dock = build_dock(&mut w, shore);
    let near = fish_near(&w, town_center);
    let boat = boat_near(&mut w, near, PlayerId(0));
    w.issue_gather(PlayerId(0), boat, near.id).unwrap();
    let around = w.building(dock).unwrap().footprint;
    let beside = |tile: TileCoord| {
        tile.x >= around.min.x - 1
            && tile.x <= around.max.x
            && tile.y >= around.min.y - 1
            && tile.y <= around.max.y
    };
    let heading_home = |w: &GameWorld| {
        w.unit(boat).unwrap().task == UnitTask::Returning
            && w.movement_order(boat)
                .is_some_and(|o| beside(o.destination.tile_floor()))
    };
    for _ in 0..20 * 300 {
        if heading_home(&w) {
            break;
        }
        w.advance();
    }
    assert!(heading_home(&w), "the ship never set out for its Dock");
    // Its route search ends at the limit: the Dock is near by air, far by sea.
    let index = w.lookup[&boat];
    w.units[index].order = None;
    w.units[index].state.moving = false;
    w.units[index].state.planning = false;
    w.set_movement_error(index, Some(crate::GameWorldError::PathBudgetExceeded));
    // Until the job gives up and a new one starts, a second later.
    for _ in 0..10 {
        w.advance();
        assert!(
            !heading_home(&w),
            "the ship searched another tile of the Dock it could not reach"
        );
    }
}
