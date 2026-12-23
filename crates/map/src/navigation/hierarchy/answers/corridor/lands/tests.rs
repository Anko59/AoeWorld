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

fn lands(answers: &PortalAnswers) -> usize {
    answers.corridors.lands.kept.read().unwrap().lands.len()
}

#[test]
fn a_kept_land_ends_every_march_where_a_full_proof_would_while_houses_come_and_go() {
    let (terrain, mut overlay) = cut_plain();
    let answers = PortalAnswers::default();
    let marches = [
        (TileCoord::new(100, 40), TileCoord::new(200, 42)),
        (TileCoord::new(100, 201), TileCoord::new(133, 202)),
        (TileCoord::new(20, 20), TileCoord::new(110, 201)),
        (TileCoord::new(140, 249), TileCoord::new(90, 250)),
        (TileCoord::new(100, 230), TileCoord::new(300, 300)),
    ];
    let mut standing = std::collections::BTreeSet::new();
    let mut shores = std::collections::BTreeSet::new();
    let mut dice = 7_u32;
    for tick in 1..=120 {
        // Houses on a grid with streets between them never close anything
        // in. In every tick one comes or goes where a march reaches the shore.
        dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let inland = (((dice >> 8) % 63) as i32, ((dice >> 20) % 63) as i32);
        let western = (31, ((dice >> 14) % 63) as i32);
        for at in [inland, western, (31, if tick % 2 == 0 { 10 } else { 50 })] {
            let house = TileRect::from_xywh(at.0 * 4 + 2, at.1 * 4 + 2, 2, 2);
            if standing.insert(at) {
                overlay.add_footprint(house).unwrap();
            } else {
                standing.remove(&at);
                overlay.remove_footprint(house);
            }
        }
        for march in marches {
            let proof = terrain
                .navigation_destination(&overlay, march.0, march.1, &|| false)
                .unwrap();
            if let Some(end) = end(&answers, &terrain, &overlay, march, tick) {
                assert_eq!(Some(end), proof, "{march:?} in tick {tick}");
            }
            if tick > 3 {
                let known = match reach(&answers, &terrain, &overlay, march, tick) {
                    Reach::Unknown => panic!("both lands are walked by now"),
                    Reach::Open => march.1,
                    Reach::Shore(tile) => tile,
                };
                assert_eq!(Some(known), proof, "{march:?} in tick {tick}");
                shores.insert((march.1, known));
            }
        }
    }
    assert_eq!(lands(&answers), 2, "one for each side of the wall");
    assert!(shores.len() > marches.len(), "houses stood on the shore");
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
fn a_felled_tree_does_not_start_the_proof_of_a_whole_continent_again() {
    // Without a known land this proof takes several ticks, and any edit
    // on the near shore voids it.
    let terrain = prepared(flat_terrain_with_water_wall(1_024, -1, 0));
    let mut overlay = ResourceOverlay::default();
    overlay
        .add_footprint(TileRect::from_xywh(543, 0, 1, 1_024))
        .unwrap();
    let answers = PortalAnswers::default();
    let march = (TileCoord::new(528, 16), TileCoord::new(912, 16));
    let shore = Some(TileCoord::new(542, 16));
    assert_eq!(end(&answers, &terrain, &overlay, march, 1), None);
    for tick in 2..12 {
        let at = tick as i32 * 40;
        overlay
            .add_footprint(TileRect::from_xywh(at, 900, 1, 1))
            .unwrap();
        assert_eq!(end(&answers, &terrain, &overlay, march, tick), shore);
    }
    // A second army elsewhere on that land finds it known.
    let second = (TileCoord::new(300, 300), TileCoord::new(700, 16));
    assert_eq!(
        reach(&answers, &terrain, &overlay, second, 12),
        Reach::Shore(TileCoord::new(542, 16))
    );
    assert_eq!(lands(&answers), 1);
    answers.forget_before(13);
    assert_eq!(lands(&answers), 0, "nobody marches there any more");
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

#[test]
fn a_plateau_nobody_can_leave_is_a_land_of_its_own_and_part_of_the_one_below() {
    use crate::navigation::hierarchy::tests::reference::cliff_fixture;
    let terrain = cliff_fixture(|x, y| x == 1 && y == 1);
    let overlay = ResourceOverlay::default();
    let answers = PortalAnswers::default();
    let (low, high) = (TileCoord::new(4, 4), TileCoord::new(48, 48));
    let nowhere = TileCoord::new(200, 200);
    for tick in [1, 2] {
        for from in [low, high] {
            let end = end(&answers, &terrain, &overlay, (from, nowhere), tick);
            assert!(end.is_some());
        }
    }
    let up = reach(&answers, &terrain, &overlay, (low, high), 2);
    assert_eq!(up, Reach::Open);
    let down = reach(&answers, &terrain, &overlay, (high, low), 2);
    assert_eq!(down, Reach::Shore(TileCoord::new(32, 32)));
}

#[test]
fn a_map_without_prepared_navigation_composes_no_land_for_a_failed_march() {
    let (_, overlay) = cut_plain();
    let terrain = flat_terrain_with_water_wall(SIDE, -1, 0);
    terrain.prepare_navigation(&overlay, &|| false).unwrap();
    let answers = PortalAnswers::default();
    let march = (TileCoord::new(100, 90), TileCoord::new(200, 90));
    let ends = (1..=5).map(|tick| end(&answers, &terrain, &overlay, march, tick));
    assert_eq!(ends.last(), Some(Some(TileCoord::new(WALL - 1, 90))));
    let known = reach(&answers, &terrain, &overlay, march, 6);
    assert_eq!((known, lands(&answers)), (Reach::Unknown, 0));
}

#[test]
fn the_shore_of_a_goal_is_named_only_once_the_goal_is_known_out_of_reach() {
    let (terrain, overlay) = cut_plain();
    let answers = PortalAnswers::default();
    let march = (TileCoord::new(100, 40), TileCoord::new(200, 42));
    assert_eq!(answers.shore(&terrain, &overlay, march, 1), None);
    for tick in 1..=5 {
        end(&answers, &terrain, &overlay, march, tick);
    }
    let shore = TileCoord::new(WALL - 1, 42);
    assert_eq!(answers.shore(&terrain, &overlay, march, 6), Some(shore));
    let near = (march.0, TileCoord::new(20, 20));
    assert_eq!(answers.shore(&terrain, &overlay, near, 6), None);
}
