use super::*;
use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
use aoe_core::TileRect;

#[test]
fn same_component_pair_keeps_both_goals_and_reuses_the_proof_after_a_distant_edit() {
    let terrain = flat_terrain_with_water_wall(64, 32, 24);
    let mut overlay = ResourceOverlay::default();
    let answers = PortalAnswers::default();
    let from = TileCoord::new(4, 17);
    let goal = TileCoord::new(52, 18);
    let (first, limited) = answers
        .corridor(&terrain, &overlay, from, goal, (1, Look::March), &|| false)
        .unwrap()
        .expect("a short road settles immediately");
    assert!(!limited);
    assert_eq!(first.last(), Some(&goal));
    assert!(first.contains(&TileCoord::new(32, 24)));
    overlay
        .add_footprint(TileRect::from_xywh(45, 54, 1, 1))
        .unwrap();
    {
        let slots = answers.corridors.slots.lock().unwrap();
        assert_eq!(slots.len(), 1);
        let cached = slots.values().next().unwrap().1.lock().unwrap();
        assert!(matches!(&*cached, Some(Held::Guide(g)) if g.valid(&overlay)));
    }
    let next = TileCoord::new(56, 23);
    let (second, limited) = answers
        .corridor(
            &terrain,
            &overlay,
            TileCoord::new(7, 29),
            next,
            (2, Look::March),
            &|| false,
        )
        .unwrap()
        .expect("a short road settles immediately");
    assert!(!limited);
    assert_eq!(second.last(), Some(&next));
    assert_eq!(&first[..first.len() - 1], &second[..second.len() - 1]);
    assert_eq!(answers.corridors.slots.lock().unwrap().len(), 1);
}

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
fn a_scout_without_enough_ground_never_claims_a_blocked_goal() {
    let terrain = flat_terrain_with_water_wall(64, 32, 24);
    let overlay = ResourceOverlay::default();
    let from = TileCoord::new(4, 17);
    let goal = TileCoord::new(52, 18);
    let prefix = Work::new(&terrain, &overlay, from, goal, &|| false)
        .unwrap()
        .scout(&terrain, 1, &|| false)
        .unwrap()
        .guide;
    assert!(prefix.partial);
    assert!(prefix.end.is_none());
    assert!(prefix.via.is_empty());
    let answers = PortalAnswers::default();
    for look in [Look::Scout, Look::March] {
        let (walk, limited) = answers
            .corridor(&terrain, &overlay, from, goal, (1, look), &|| false)
            .unwrap()
            .expect("a short road settles immediately");
        assert!(!limited);
        assert_eq!(walk.last(), Some(&goal));
        assert!(walk.contains(&TileCoord::new(32, 24)));
    }
    assert_eq!(answers.corridors.slots.lock().unwrap().len(), 2);
}

#[test]
fn the_forward_tree_can_guide_an_actual_leg_before_the_goal_is_proved() {
    // The prepared water raster has only 64 samples per side. These
    // walls are in world tiles so the crossing is exactly one tile wide.
    let terrain = flat_terrain_with_water_wall(512, -1, 0);
    let mut overlay = ResourceOverlay::default();
    overlay
        .add_footprint(TileRect::from_xywh(256, 0, 1, 64))
        .unwrap();
    overlay
        .add_footprint(TileRect::from_xywh(256, 65, 1, 447))
        .unwrap();
    let from = TileCoord::new(4, 65);
    let goal = TileCoord::new(500, 65);
    let prefix = Work::new(&terrain, &overlay, from, goal, &|| false)
        .unwrap()
        .scout(&terrain, 8 * grid::CELLS as u32, &|| false)
        .unwrap()
        .guide;
    assert!(prefix.partial);
    let at = prefix.end.unwrap();
    assert!(at.x >= 32 && at.x < 256);
    assert!(!prefix.via.is_empty());
    assert_eq!(chunk_of(*prefix.via.last().unwrap()), chunk_of(at));
    let full = Work::new(&terrain, &overlay, from, goal, &|| false)
        .unwrap()
        .scout(&terrain, u32::MAX, &|| false)
        .unwrap()
        .guide;
    assert_eq!(full.end, Some(goal));
    assert!(!full.partial);
    assert!(full.via.contains(&TileCoord::new(256, 64)));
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

#[test]
fn a_march_hands_the_rest_of_its_road_to_the_next_component_between_ticks() {
    let terrain = flat_terrain_with_water_wall(128, -1, 0);
    let overlay = ResourceOverlay::default();
    let answers = PortalAnswers::default();
    let goal = TileCoord::new(116, 18);
    let ask = |from, tick| {
        answers
            .corridor(&terrain, &overlay, from, goal, (tick, Look::March), &|| {
                false
            })
            .unwrap()
            .unwrap()
    };
    let (path, partial) = ask(TileCoord::new(4, 17), 1);
    assert!(!partial);
    let next = *path.iter().find(|tile| chunk_of(**tile).0 == 1).unwrap();
    let index = path.iter().position(|&tile| tile == next).unwrap();
    assert_eq!(answers.corridors.slots.lock().unwrap().len(), 1);
    answers.corridors.expire(0);
    let count = answers.corridors.slots.lock().unwrap().len();
    assert!(count > 1);
    let (rest, partial) = ask(next, 2);
    assert!(!partial);
    assert_eq!(rest, path[index + 1..]);
    assert_eq!(answers.corridors.slots.lock().unwrap().len(), count);
    answers.corridors.expire(2);
    assert_eq!(answers.corridors.slots.lock().unwrap().len(), 1);
    answers.corridors.expire(3);
    assert!(answers.corridors.slots.lock().unwrap().is_empty());
}

#[test]
fn a_scout_does_not_send_a_column_into_the_strip_behind_a_chunk_seam() {
    // The row beside a long wall is in the next chunk. The best tile the
    // scout sees is closer than its representative start, but the march
    // may already stand two tiles from it. Leave that bend to the full proof.
    let terrain = flat_terrain_with_water_wall(1024, -1, 0);
    let mut overlay = ResourceOverlay::default();
    overlay
        .add_footprint(TileRect::from_xywh(34, 0, 1, 992))
        .unwrap();
    let from = TileCoord::new(16, 80);
    let goal = TileCoord::new(912, 80);
    let mut work = Work::new(&terrain, &overlay, from, goal, &|| false).unwrap();
    let mut allowance = 48 * grid::CELLS as u32;
    assert!(
        work.proof
            .poll(&terrain, &mut allowance, None, &|| false)
            .unwrap()
            .is_none()
    );
    let tile = work.proof.advance_front().expect("the next chunk is open");
    assert_eq!(tile.x, 33);
    let prefix = work.scout(&terrain, 0, &|| false).unwrap().guide;
    assert!(prefix.partial);
    assert_eq!(prefix.end, None);
    assert!(prefix.via.is_empty());
}

#[test]
fn more_armies_this_tick_do_not_advance_the_same_long_proof() {
    // The start component reaches 17 by 32 chunks. The opposite shore
    // is large too. There is no provisional waypoint past this wall.
    let terrain = flat_terrain_with_water_wall(1024, -1, 0);
    let mut overlay = ResourceOverlay::default();
    overlay
        .add_footprint(TileRect::from_xywh(543, 0, 1, 1024))
        .unwrap();
    let answers = PortalAnswers::default();
    let goal = TileCoord::new(912, 16);
    let ask = |x, tick| {
        answers
            .corridor(
                &terrain,
                &overlay,
                TileCoord::new(x, 16),
                goal,
                (tick, Look::March),
                &|| false,
            )
            .unwrap()
    };
    assert!(ask(528, 7).is_none());
    for x in 512..543 {
        assert!(ask(x, 7).is_none(), "shared work advanced twice at tick 7");
    }
    let (road, partial) = (8..=12)
        .find_map(|tick| ask(528, tick))
        .expect("the same frontier continues across ticks");
    assert!(!partial);
    assert_eq!(road.last(), Some(&TileCoord::new(542, 16)));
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

#[test]
fn the_shared_road_to_the_shore_notices_a_gate_opening_far_from_it() {
    let terrain = flat_terrain_with_water_wall(256, -1, 0);
    let mut overlay = ResourceOverlay::default();
    let gate = TileRect::from_xywh(160, 192, 1, 1);
    for part in [
        TileRect::from_xywh(160, 0, 1, 192),
        gate,
        TileRect::from_xywh(160, 193, 1, 63),
    ] {
        overlay.add_footprint(part).unwrap();
    }
    let answers = PortalAnswers::default();
    let goal = TileCoord::new(208, 16);
    let from = TileCoord::new(4, 17);
    let ask = |map: &ResourceOverlay, at, tick| {
        answers
            .corridor(&terrain, map, at, goal, (tick, Look::Whole), &|| false)
            .unwrap()
            .unwrap()
    };
    let (path, partial) = ask(&overlay, from, 1);
    assert!(!partial);
    assert_eq!(path.last(), Some(&TileCoord::new(159, 16)));
    let at = path.iter().position(|&tile| chunk_of(tile).0 == 1).unwrap();
    answers.corridors.expire(0);
    let count = answers.corridors.slots.lock().unwrap().len();
    assert!(count > 1, "the nearest shore was shared");
    overlay
        .add_footprint(TileRect::from_xywh(234, 237, 1, 1))
        .unwrap();
    let (tail, partial) = ask(&overlay, path[at], 2);
    assert!(!partial);
    assert_eq!(tail, path[at + 1..]);
    assert_eq!(answers.corridors.slots.lock().unwrap().len(), count);
    overlay.remove_footprint(gate);
    let (open, partial) = ask(&overlay, path[at], 3);
    assert!(!partial);
    assert_eq!(open.last(), Some(&goal));
    assert!(open.contains(&gate.min));
}

#[test]
fn a_long_proof_after_an_edit_still_runs_in_slices() {
    // At least 17 by 32 chunks must be ruled out. No prepared land to
    // short-circuit the second search.
    let terrain = flat_terrain_with_water_wall(1024, -1, 0);
    let mut overlay = ResourceOverlay::default();
    overlay
        .add_footprint(TileRect::from_xywh(543, 0, 1, 1024))
        .unwrap();
    let answers = PortalAnswers::default();
    let from = TileCoord::new(528, 16);
    let goal = TileCoord::new(912, 16);
    let ask = |map: &ResourceOverlay, tick| {
        answers
            .corridor(&terrain, map, from, goal, (tick, Look::Whole), &|| false)
            .unwrap()
    };
    assert!(ask(&overlay, 1).is_none());
    overlay
        .add_footprint(TileRect::from_xywh(10, 900, 1, 1))
        .unwrap();
    let retry = (2..=8)
        .find(|&tick| {
            assert!(ask(&overlay, tick).is_none());
            let slots = answers.corridors.slots.lock().unwrap();
            let held = slots.values().next().unwrap().1.lock().unwrap();
            matches!(&*held, Some(Held::Retry { .. }))
        })
        .expect("an off-path edit invalidated the negative proof");
    assert!(ask(&overlay, retry).is_none());
    assert!(ask(&overlay, retry + 1).is_none());
    let (path, partial) = (retry + 2..=retry + 8)
        .find_map(|tick| ask(&overlay, tick))
        .expect("the retry makes progress each tick");
    assert!(!partial);
    assert_eq!(path.last(), Some(&TileCoord::new(542, 16)));
}
