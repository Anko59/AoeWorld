//! Capturing collision for retained searches must not rebuild terrain.
//! Complete native static preparation is covered by the snapshot tests.
use super::super::*;
use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;

#[test]
fn a_suspended_portal_search_uses_its_pinned_ground_for_endpoint_attachments() {
    let generator = flat_terrain_with_water_wall(128, -1, -1);
    let ground = ResourceOverlay::default();
    generator.prepare_navigation(&ground, &|| false).unwrap();
    let origin = TileCoord::new(8, 31);
    let goal = TileCoord::new(96, 31);
    let mut search = incremental::Search::new(origin, goal, 64);
    assert_eq!(
        search.poll_overlay(&generator, &ground, &mut 1, None, &|| false),
        Ok(None)
    );
    let mut changed = ground.clone();
    changed
        .add_footprint(aoe_core::TileRect::from_xywh(goal.x, goal.y, 1, 1))
        .unwrap();
    generator.prepare_navigation(&changed, &|| false).unwrap();

    let result = (0..8)
        .find_map(|_| {
            search
                .poll_overlay(&generator, &changed, &mut 65_536, None, &|| false)
                .unwrap()
        })
        .expect("the small route finishes");
    assert!(
        matches!(result, HierarchicalOutcome::Path { .. }),
        "{result:?}"
    );
}
