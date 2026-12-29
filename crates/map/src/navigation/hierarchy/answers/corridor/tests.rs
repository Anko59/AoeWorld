use super::*;
use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
use aoe_core::TileRect;

#[test]
fn closing_the_only_gap_recomputes_each_nearest_tile_even_with_a_shared_target_component() {
    let terrain = flat_terrain_with_water_wall(64, 32, 24);
    let mut overlay = ResourceOverlay::default();
    let answers = PortalAnswers::default();
    let from = TileCoord::new(4, 17);
    let route = |map: &ResourceOverlay, y| {
        answers
            .corridor(
                &terrain,
                map,
                from,
                TileCoord::new(52, y),
                (1, Look::March),
                &|| false,
            )
            .unwrap()
            .expect("a short road settles immediately")
            .0
    };
    let path = route(&overlay, 18);
    assert_eq!(path.last(), Some(&TileCoord::new(52, 18)));
    let barrier = TileRect::from_xywh(32, 24, 1, 1);
    overlay.add_footprint(barrier).unwrap();
    for y in [18, 19, 21] {
        assert_eq!(route(&overlay, y).last(), Some(&TileCoord::new(31, y)));
    }
    overlay.remove_footprint(barrier);
    assert_eq!(path, route(&overlay, 18));
}

#[test]
fn a_crossing_closed_during_a_search_is_rechecked_before_anyone_uses_it() {
    let terrain = flat_terrain_with_water_wall(64, 32, 24);
    let mut overlay = ResourceOverlay::default();
    let answers = PortalAnswers::default();
    let from = TileCoord::new(4, 17);
    let goal = TileCoord::new(52, 18);
    let component = |tile| {
        let ground = Ground::new(&terrain, &overlay, &|| false);
        let key = chunk_of(tile);
        let chunk = ground.component_graph(key).unwrap();
        let label = chunk.label(grid::index(tile));
        ((key, label), representative(&chunk, key, label).unwrap())
    };
    let (here, origin) = component(from);
    let (_, destination) = component(goal);
    let slot = answers
        .corridors
        .slot((here, destination, Look::March), 1)
        .unwrap();
    let mut work = Work::new(&terrain, &overlay, origin, destination, &|| false).unwrap();
    assert!(
        work.advance(&terrain, 1, Look::March, &|| false)
            .unwrap()
            .is_none()
    );
    work.tick = 1;
    *slot.lock().unwrap() = Some(Held::Work(Box::new(work)));
    overlay
        .add_footprint(TileRect::from_xywh(32, 24, 1, 1))
        .unwrap();
    let ask = |tick| {
        answers
            .corridor(&terrain, &overlay, from, goal, (tick, Look::March), &|| {
                false
            })
            .unwrap()
    };
    assert!(ask(2).is_none());
    assert!(
        ask(2).is_none(),
        "a second asker cannot advance another slice"
    );
    // Another edit before the retry must not restart the wait, nor
    // return yesterday's nearest tile when the crossing is open again.
    let mut reopened = overlay.clone();
    reopened.remove_footprint(TileRect::from_xywh(32, 24, 1, 1));
    let (route, partial) = answers
        .corridor(&terrain, &reopened, from, goal, (3, Look::March), &|| false)
        .unwrap()
        .expect("settles on the current terrain despite edits on consecutive ticks");
    assert!(!partial);
    assert_eq!(route.last(), Some(&goal));
    let (route, partial) = ask(4).unwrap();
    assert!(!partial);
    assert_eq!(route.last(), Some(&TileCoord::new(31, 18)));

    // The route quality probe has no game clock. Even when a live
    // frontier on earlier ground exists, it must settle in this call.
    let mut stale = Work::new(&terrain, &reopened, origin, destination, &|| false).unwrap();
    assert!(
        stale
            .advance(&terrain, 1, Look::March, &|| false)
            .unwrap()
            .is_none()
    );
    stale.tick = 5;
    *slot.lock().unwrap() = Some(Held::Work(Box::new(stale)));
    assert_eq!(ask(0), Some((route, false)));
}

/// A long wall with its only gap far to the side: the stretch nearest the
/// goal ends in front of the wall.
#[test]
fn a_march_past_a_dead_end_waits_for_the_whole_road() {
    let terrain = flat_terrain_with_water_wall(2_048, -1, 0);
    let mut overlay = ResourceOverlay::default();
    overlay
        .add_footprint(TileRect::from_xywh(1_024, 0, 1, 1_900))
        .unwrap();
    overlay
        .add_footprint(TileRect::from_xywh(1_024, 1_901, 1, 147))
        .unwrap();
    let answers = PortalAnswers::default();
    let goal = TileCoord::new(1_100, 65);
    let ask = |look| {
        (1..200)
            .find_map(|tick| {
                answers
                    .corridor(
                        &terrain,
                        &overlay,
                        TileCoord::new(600, 65),
                        goal,
                        (tick, look),
                        &|| false,
                    )
                    .unwrap()
            })
            .expect("settles within the ticks")
    };
    let (first, partial) = ask(Look::March);
    assert!(partial);
    assert!(first.last().unwrap().x < 1_024);
    let (road, partial) = ask(Look::Whole);
    assert!(!partial);
    assert!(road.contains(&TileCoord::new(1_024, 1_900)));
    assert_eq!(road.last(), Some(&goal));
}
