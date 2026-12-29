use super::*;
use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
use aoe_core::TileRect;

const SIDE: i32 = 256;
const WALL: i32 = 128;
const GAP: i32 = 100;

fn prepared(terrain: MapChunkGenerator) -> MapChunkGenerator {
    let side = terrain.navigation_chunk_side();
    let chunk = |(x, y)| terrain.prepare_static_navigation_chunk(x, y, &|| false);
    let chunks = (0..side)
        .flat_map(|y| (0..side).map(move |x| (x, y)))
        .map(|key| chunk(key).unwrap())
        .collect();
    terrain.install_static_navigation(chunks).unwrap();
    terrain
}

/// A plain cut in two by a wall one tile thick.
fn cut_plain() -> (MapChunkGenerator, ResourceOverlay) {
    let mut overlay = ResourceOverlay::default();
    for (y, height) in [(0, GAP), (GAP, 1), (GAP + 1, SIDE - GAP - 1)] {
        overlay
            .add_footprint(TileRect::from_xywh(WALL, y, 1, height))
            .unwrap();
    }
    let terrain = prepared(flat_terrain_with_water_wall(SIDE, -1, 0));
    terrain.prepare_navigation(&overlay, &|| false).unwrap();
    (terrain, overlay)
}

fn gap() -> TileRect {
    TileRect::from_xywh(WALL, GAP, 1, 1)
}

/// Where a march asked for in `tick` ends, once its road is settled.
fn end(
    answers: &PortalAnswers,
    terrain: &MapChunkGenerator,
    overlay: &ResourceOverlay,
    (from, goal): (TileCoord, TileCoord),
    tick: u64,
) -> Option<TileCoord> {
    answers.forget_before(tick.saturating_sub(300));
    let (road, partial) = answers
        .corridor(terrain, overlay, from, goal, (tick, Look::March), &|| false)
        .unwrap()?;
    (!partial).then(|| *road.last().unwrap())
}

/// What the kept lands say in `tick`.
fn reach(
    answers: &PortalAnswers,
    terrain: &MapChunkGenerator,
    overlay: &ResourceOverlay,
    (from, goal): (TileCoord, TileCoord),
    tick: u64,
) -> Reach {
    let ground = Ground::new(terrain, overlay, &|| false);
    let at = place(&ground, from).unwrap().unwrap();
    let lands = &answers.corridors.lands;
    lands.reach(&ground, at, goal, tick).unwrap()
}

#[test]
fn a_gap_in_the_wall_joins_two_lands_and_closing_it_parts_them() {
    let (terrain, mut overlay) = cut_plain();
    let answers = PortalAnswers::default();
    let march = (TileCoord::new(100, 90), TileCoord::new(200, 90));
    let shore = TileCoord::new(WALL - 1, 90);
    for tick in [1, 2] {
        let end = end(&answers, &terrain, &overlay, march, tick);
        assert_eq!(end, Some(shore));
    }
    let known = reach(&answers, &terrain, &overlay, march, 2);
    assert_eq!(known, Reach::Shore(shore));

    overlay.remove_footprint(gap());
    let open = end(&answers, &terrain, &overlay, march, 3);
    assert_eq!(open, Some(march.1), "seen in the tick it opens");
    assert_eq!(
        reach(&answers, &terrain, &overlay, march, 3),
        Reach::Open,
        "the land has grown through the gap"
    );

    overlay.add_footprint(gap()).unwrap();
    let closed = end(&answers, &terrain, &overlay, march, 4);
    assert_eq!(closed, Some(shore), "a proof finds the split");
    let again = end(&answers, &terrain, &overlay, march, 5);
    assert_eq!(again, Some(shore));
    let known = reach(&answers, &terrain, &overlay, march, 5);
    assert_eq!(known, Reach::Shore(shore), "the land is walked anew");
}

#[test]
fn a_house_on_an_island_beyond_a_corner_bridge_leaves_it_on_the_land() {
    // The deck crosses from chunk (0, 0) to (1, 1) at their common corner.
    // A wall parts that island from the chunk beside it.
    let terrain = prepared(flat_terrain_with_water_wall(64, 32, -1));
    let mut overlay = ResourceOverlay::default();
    let deck = aoe_core::BridgeSpan::new(TileCoord::new(31, 31), TileCoord::new(33, 33)).unwrap();
    overlay.add_bridge_foundation(deck).unwrap();
    assert!(overlay.complete_bridge(deck));
    overlay
        .add_footprint(TileRect::from_xywh(33, 31, 31, 1))
        .unwrap();
    let answers = PortalAnswers::default();
    let from = TileCoord::new(20, 10);
    let (beyond, island) = (TileCoord::new(50, 10), TileCoord::new(50, 50));
    for tick in [1, 2] {
        let end = end(&answers, &terrain, &overlay, (from, beyond), tick);
        assert_eq!(end, Some(TileCoord::new(31, 10)));
    }
    let known = reach(&answers, &terrain, &overlay, (from, island), 2);
    assert_eq!(known, Reach::Open);
    overlay
        .add_footprint(TileRect::from_xywh(44, 44, 3, 3))
        .unwrap();
    let known = reach(&answers, &terrain, &overlay, (from, island), 3);
    assert_eq!(known, Reach::Open, "only the island's chunk has changed");
}
