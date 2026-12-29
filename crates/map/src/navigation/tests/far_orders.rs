//! A far order must not wait for a whole-route search: the planner emits a
//! first proven leg from one tick of work and plans the rest as it is used.
use super::*;

/// One tick of planner work, as the world route budget was before #978.
const TICK_WORK: u32 = 16_384;
fn assert_walkable_steps(terrain: &MapChunkGenerator, tiles: &[TileCoord]) {
    assert!(tiles.windows(2).all(|pair| {
        (pair[0].x - pair[1].x).abs() <= 1
            && (pair[0].y - pair[1].y).abs() <= 1
            && terrain
                .edge_between(pair[0], pair[1])
                .eq(&EdgePassability::Passable)
    }));
}

#[test]
fn walled_far_route_starts_at_once_and_still_finds_the_distant_gateway() {
    // 64 water samples over 256 tiles: the wall is four tiles thick and its
    // only gateway lies about 80 tiles north of the straight line, farther
    // than one tick of search reaches.
    const WALLED_WIDTH: i32 = 256;
    let terrain = flat_terrain_with_water_wall(WALLED_WIDTH, 32, 30);
    let origin = TileCoord::new(8, 200);
    let destination = TileCoord::new(250, 200);
    let overlay = ResourceOverlay::default();
    assert!(super::walkable(&terrain, origin) && super::walkable(&terrain, destination));
    assert!(
        (origin.x..destination.x).any(|x| !super::walkable(&terrain, TileCoord::new(x, origin.y))),
        "fixture wall must block the straight line"
    );

    let mut planner = RoutePlanner::new(origin, destination, MAX_ROUTE_PLANNER_WORK);
    let mut tiles = vec![origin];
    let mut polls_before_first_leg = None;
    for poll in 1..=4_096_u32 {
        match planner.poll(&terrain, &overlay, TICK_WORK, &|| false) {
            RoutePlannerPoll::Pending => {}
            RoutePlannerPoll::Path(path) => {
                polls_before_first_leg.get_or_insert(poll);
                assert_eq!(path.tiles.first(), tiles.last());
                tiles.extend(path.tiles.into_iter().skip(1));
                if planner.is_terminal() {
                    break;
                }
            }
            other => panic!("walled far route failed: {other:?}"),
        }
    }
    assert_eq!(polls_before_first_leg, Some(1));
    assert_eq!(tiles.last(), Some(&destination));
    assert_walkable_steps(&terrain, &tiles);
    assert!(tiles.iter().all(|tile| super::walkable(&terrain, *tile)));
    assert!(tiles.iter().any(|tile| tile.y < 140), "used the gateway");
    assert!(planner.peak_retained_entries() <= MAX_ROUTE_PLANNER_NODES);
}

#[test]
fn guided_river_detour_is_the_same_with_small_budget_partitions() {
    let terrain = flat_terrain_with_water_wall(256, 32, 5);
    let (from, to) = (TileCoord::new(80, 180), TileCoord::new(220, 180));
    let mut a = RoutePlanner::new(from, to, 131_072);
    let mut b = RoutePlanner::new(from, to, 131_072);
    let collect = |planner: &mut RoutePlanner, budget| {
        let mut tiles = vec![from];
        for _ in 0..131_072 {
            match planner.poll(&terrain, &ResourceOverlay::default(), budget, &|| false) {
                RoutePlannerPoll::Pending => {}
                RoutePlannerPoll::Path(path) => {
                    assert_eq!(path.tiles.first(), tiles.last());
                    tiles.extend(path.tiles.into_iter().skip(1));
                    if planner.is_terminal() {
                        return tiles;
                    }
                }
                other => panic!("guided route failed: {other:?}"),
            }
        }
        panic!("guided route never completed")
    };
    let expected = collect(&mut a, TICK_WORK);
    let actual = collect(&mut b, 127);
    assert_eq!(expected.last(), Some(&to));
    assert_eq!(actual, expected);
    assert_eq!(a.work(), b.work());
    let mut ah = blake3::Hasher::new();
    let mut bh = blake3::Hasher::new();
    a.update_hash(&mut ah);
    b.update_hash(&mut bh);
    assert_eq!(ah.finalize(), bh.finalize());
}
