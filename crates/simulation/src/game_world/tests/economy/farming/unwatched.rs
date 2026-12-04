//! Office mode for farms (#1370 B2): a farmer no person watches banks what
//! its farm grows, a load a trip, and walks no trip to the Mill.
use super::*;
use crate::HumanView;

/// Food banked and farm return routes asked for over 6,000 ticks of one
/// farmer at its farm beside the Mill; a person at seat 1 looks at the farm
/// when `watched`, else far away.
fn farmed(watched: bool) -> (u32, u64) {
    let (mut world, _, _, farm) = mill_and_farm();
    finish(&mut world, farm, 700);
    world.set_unwatched_trips(true);
    world.set_human_seats(&[PlayerId(1)]);
    let look = if watched {
        at(100, 100)
    } else {
        at(2_000, 2_000)
    };
    world.set_human_views(&[HumanView {
        player: PlayerId(1),
        region: aoe_core::TileRect::from_xywh(look.x - 16, look.y - 16, 64, 36),
        unit_zoom: true,
    }]);
    let (food, routes) = (stock(&world).0, world.gather_work().farm_return_routes);
    advance(&mut world, 6_000);
    (
        stock(&world).0 - food,
        world.gather_work().farm_return_routes - routes,
    )
}

#[test]
fn an_unwatched_farmer_banks_the_watched_food_within_fifteen_percent_without_routes() {
    let (watched, watched_routes) = farmed(true);
    let (unwatched, unwatched_routes) = farmed(false);
    assert!(
        watched > 0 && watched_routes > 0,
        "{watched} {watched_routes}"
    );
    let gap = (f64::from(unwatched) - f64::from(watched)) / f64::from(watched);
    assert!(
        gap.abs() <= 0.15,
        "food: unwatched {unwatched} against watched {watched} ({:+.1}%)",
        gap * 100.0
    );
    assert_eq!(
        unwatched_routes, 0,
        "unwatched farm return routes (watched {watched_routes})"
    );
}
