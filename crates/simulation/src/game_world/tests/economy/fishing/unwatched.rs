//! Office mode for fishing ships (#1370 B2): a ship no person watches banks
//! its catch at a Dock on its water, a load a trip, and sails no trip.
use super::*;
use crate::HumanView;

/// Food banked and return routes asked for over 18,000 ticks (about 17
/// loads: at 6,000 one trip is a sixth of the catch) by a fishing
/// ship on deep fish; a person at seat 1 looks at the whole coast when
/// `watched`, else at nothing of it.
fn fished(watched: bool) -> (u32, u64) {
    let mut world = coast();
    world
        .place_town_center(PlayerId(0), TileCoord::new(10, 10))
        .unwrap();
    let origin = site(&world);
    build_dock(&mut world, origin);
    let crate::Terrain::Map { generator, .. } = world.terrain() else {
        panic!()
    };
    let node = (0..5)
        .flat_map(|cy| (0..8).flat_map(move |cx| generator.chunk(cx, cy).unwrap().resources))
        .find(|n| n.object == ObjectKind::DeepFish && n.tile.y > 8)
        .unwrap();
    let ship = [(0, -1), (-1, 0), (1, 0), (0, 1)]
        .into_iter()
        .find_map(|(dx, dy)| {
            let tile = TileCoord::new(node.tile.x + dx, node.tile.y + dy);
            world
                .spawn_kind(
                    PlayerId(0),
                    UnitKind::FishingShip,
                    WorldPosition::from_tile_center(tile).unwrap(),
                )
                .ok()
        })
        .expect("a ship beside the fish");
    world.issue_gather(PlayerId(0), ship, node.id).unwrap();
    world.set_unwatched_trips(true);
    world.set_human_seats(&[PlayerId(1)]);
    let (side, far) = (world.config().width_tiles, 100_000);
    let region = if watched {
        aoe_core::TileRect::from_xywh(0, 0, side, side)
    } else {
        aoe_core::TileRect::from_xywh(far, far, 64, 36)
    };
    world.set_human_views(&[HumanView {
        player: PlayerId(1),
        region,
        unit_zoom: true,
    }]);
    let food = world.player_economy(PlayerId(0)).unwrap().stockpile.food;
    let routes = world.gather_work().return_routes;
    advance(&mut world, 18_000);
    (
        world.player_economy(PlayerId(0)).unwrap().stockpile.food - food,
        world.gather_work().return_routes - routes,
    )
}

#[test]
fn an_unwatched_fishing_ship_banks_the_watched_catch_within_fifteen_percent_without_routes() {
    let (watched, watched_routes) = fished(true);
    let (unwatched, unwatched_routes) = fished(false);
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
        "unwatched return routes (watched {watched_routes})"
    );
}
