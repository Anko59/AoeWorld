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
        .corridor(&terrain, &overlay, from, goal, (1, false), &|| false)
        .unwrap();
    assert!(!limited);
    assert_eq!(first.last(), Some(&goal));
    assert!(first.contains(&TileCoord::new(32, 24)));
    overlay
        .add_footprint(TileRect::from_xywh(45, 54, 1, 1))
        .unwrap();
    {
        let slots = answers.corridors.0.lock().unwrap();
        assert_eq!(slots.len(), 1);
        let cached = slots.values().next().unwrap().1.lock().unwrap();
        assert!(cached.as_ref().unwrap().valid(&overlay));
    }
    let next = TileCoord::new(56, 23);
    let (second, limited) = answers
        .corridor(
            &terrain,
            &overlay,
            TileCoord::new(7, 29),
            next,
            (2, false),
            &|| false,
        )
        .unwrap();
    assert!(!limited);
    assert_eq!(second.last(), Some(&next));
    assert_eq!(&first[..first.len() - 1], &second[..second.len() - 1]);
    assert_eq!(answers.corridors.0.lock().unwrap().len(), 1);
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
                (1, false),
                &|| false,
            )
            .unwrap()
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
    let prefix = solve(&terrain, &overlay, from, goal, Some(1), &|| false).unwrap();
    assert!(prefix.partial);
    assert!(prefix.end.is_none());
    assert!(prefix.via.is_empty());
    let answers = PortalAnswers::default();
    for scout in [true, false] {
        let (walk, limited) = answers
            .corridor(&terrain, &overlay, from, goal, (1, scout), &|| false)
            .unwrap();
        assert!(!limited);
        assert_eq!(walk.last(), Some(&goal));
        assert!(walk.contains(&TileCoord::new(32, 24)));
    }
    assert_eq!(answers.corridors.0.lock().unwrap().len(), 2);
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
    let prefix = solve(
        &terrain,
        &overlay,
        from,
        goal,
        Some(8 * grid::CELLS as u32),
        &|| false,
    )
    .unwrap();
    assert!(prefix.partial);
    let at = prefix.end.unwrap();
    assert!(at.x >= 32 && at.x < 256);
    assert!(!prefix.via.is_empty());
    assert_eq!(chunk_of(*prefix.via.last().unwrap()), chunk_of(at));
    let full = solve(&terrain, &overlay, from, goal, None, &|| false).unwrap();
    assert_eq!(full.end, Some(goal));
    assert!(!full.partial);
    assert!(full.via.contains(&TileCoord::new(256, 64)));
}
