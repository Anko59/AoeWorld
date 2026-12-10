//! Shared portal answers: a route found in one tick answers later ticks
//! only, from any origin on it, and never across a chunk that changed.
use super::super::incremental::Search;
use super::super::*;
use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
use crate::{ResourceKind, ResourceNode};

fn waypoints(
    generator: &MapChunkGenerator,
    overlay: &ResourceOverlay,
    answers: &PortalAnswers,
    tick: u64,
    from: TileCoord,
    to: TileCoord,
) -> Vec<TileCoord> {
    generator.prepare_navigation(overlay, &|| false).unwrap();
    let mut search = Search::new(from, to, DEFAULT_HIERARCHY_EXPANSIONS);
    loop {
        let mut budget = 1 << 20;
        let shared = Some((answers, tick));
        match search
            .poll_overlay(generator, overlay, &mut budget, shared, &|| false)
            .unwrap()
        {
            Some(HierarchicalOutcome::Path { waypoints, .. }) => return waypoints,
            Some(other) => panic!("{other:?}"),
            None => {}
        }
    }
}

#[test]
fn a_route_answers_later_ticks_from_its_origin_and_from_on_its_way() {
    let generator = flat_terrain_with_water_wall(512, -1, -1);
    let overlay = ResourceOverlay::default();
    let answers = PortalAnswers::default();
    let (from, to) = (TileCoord::new(10, 20), TileCoord::new(480, 20));
    let found = waypoints(&generator, &overlay, &answers, 5, from, to);
    assert!(found.len() > 4, "{found:?}");
    assert_eq!(answers.counts(), (0, 1));
    // The same tick searches again: which worker finished first must not
    // decide another search's answer.
    assert_eq!(
        waypoints(&generator, &overlay, &answers, 5, from, to),
        found
    );
    assert_eq!(answers.counts(), (0, 2));
    let near = TileCoord::new(12, 25);
    assert_eq!(
        waypoints(&generator, &overlay, &answers, 6, near, to),
        found
    );
    let on_the_way = found[found.len() / 2];
    let suffix = waypoints(&generator, &overlay, &answers, 6, on_the_way, to);
    assert!(found.ends_with(&suffix), "{suffix:?} of {found:?}");
    assert_eq!(answers.counts().0, 2);
}

#[test]
fn a_changed_chunk_on_the_route_is_searched_again() {
    let generator = flat_terrain_with_water_wall(512, -1, -1);
    let mut overlay = ResourceOverlay::default();
    let answers = PortalAnswers::default();
    let (from, to) = (TileCoord::new(10, 20), TileCoord::new(480, 20));
    let found = waypoints(&generator, &overlay, &answers, 1, from, to);
    let middle = found[found.len() / 2];
    let tree =
        ResourceNode::starting(TileCoord::new(middle.x, middle.y + 3), ResourceKind::Wood).unwrap();
    overlay.insert_starting_resource(&generator, tree).unwrap();
    waypoints(&generator, &overlay, &answers, 2, from, to);
    assert_eq!(answers.counts(), (0, 2));
    // Forgotten answers answer nothing.
    answers.forget_before(3);
    assert!(answers.is_empty());
}
