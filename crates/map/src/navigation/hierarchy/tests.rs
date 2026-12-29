mod budget;
mod lands;
mod preparation;
pub(super) mod reference;
mod static_data;
mod water;

use super::{ChunkPortals, Ground, HierarchicalOutcome, Portal, PortalCache, hierarchical_route};
use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;

use aoe_core::TileCoord;
use std::sync::{Arc, OnceLock};

fn lower_bound(a: TileCoord, b: TileCoord) -> u64 {
    u64::from((a.x - b.x).unsigned_abs().max((a.y - b.y).unsigned_abs())) * 1_024
}

#[test]
fn a_1600_tile_route_is_found_over_chunks_deterministically_and_within_bound() {
    let generator = flat_terrain_with_water_wall(4_096, -1, -1);
    let (origin, destination) = (TileCoord::new(100, 200), TileCoord::new(1_700, 900));
    let first = hierarchical_route(&generator, origin, destination, 2_048).expect("route");
    let again = hierarchical_route(
        &flat_terrain_with_water_wall(4_096, -1, -1),
        origin,
        destination,
        2_048,
    )
    .expect("route");
    assert_eq!(first, again, "a cold cache must give the same answer");
    let HierarchicalOutcome::Path { waypoints, cost } = first else {
        panic!("expected a path, got {first:?}");
    };
    assert!(waypoints.len() >= 2 * 49 && waypoints.len() % 2 == 0);
    assert!(cost >= lower_bound(origin, destination));
    for entrance in waypoints.chunks(2) {
        let (a, b) = (entrance[0], entrance[1]);
        assert_eq!((a.x - b.x).abs() + (a.y - b.y).abs(), 1);
        assert_ne!(
            (a.x.div_euclid(32), a.y.div_euclid(32)),
            (b.x.div_euclid(32), b.y.div_euclid(32))
        );
    }
    assert_eq!(
        hierarchical_route(&generator, origin, destination, 3),
        Ok(HierarchicalOutcome::Bounded)
    );
}

fn portals_of(count: usize) -> Arc<ChunkPortals> {
    let at = TileCoord::new(0, 0);
    Arc::new(ChunkPortals {
        portals: vec![
            Portal {
                tile: at,
                cross: at,
                crossing_cost: 0,
                bidirectional: true,
            };
            count
        ],
        costs: OnceLock::new(),
        labels: super::grid::Labels::Empty,
        components: 0,
        links: Vec::new(),
        packed: None,
        steps: OnceLock::new(),
    })
}

#[test]
fn the_portal_cache_is_bounded_by_bytes_and_evicts_the_oldest_chunk() {
    let one = portals_of(40).bytes();
    let mut cache = PortalCache::with_limit(one * 5);
    for x in 0..5 {
        cache.insert((x, 0), [0; 32], portals_of(40));
    }
    assert_eq!((cache.len(), cache.retained_bytes()), (5, one * 5));
    // Touching chunk 0 makes chunk 1 the least recently used.
    assert!(cache.chunk((0, 0), [0; 32]).is_some());
    cache.insert((9, 9), [0; 32], portals_of(40));
    assert!(cache.retained_bytes() <= one * 5);
    assert!(
        cache.chunk((0, 0), [0; 32]).is_some(),
        "the touched chunk survives"
    );
    assert!(
        cache.chunk((1, 0), [0; 32]).is_none(),
        "the oldest chunk is evicted"
    );
    assert!(cache.chunk((9, 9), [0; 32]).is_some());
    // Many large entries never exceed the limit, whatever their number.
    for x in 0..200 {
        cache.insert((x, 5), [0; 32], portals_of(40));
        assert!(cache.retained_bytes() <= one * 5);
    }
}

#[test]
fn depleted_gateway_and_restored_overlay_update_only_the_current_graph() {
    use crate::{ResourceKind, ResourceNode, ResourceOverlay};
    let generator = flat_terrain_with_water_wall(64, 32, 5);
    let mut overlay = ResourceOverlay::default();
    let (origin, target) = (TileCoord::new(1, 20), TileCoord::new(62, 20));
    generator.prepare_navigation(&overlay, &|| false).unwrap();
    assert_eq!(
        generator
            .navigation_destination(&overlay, origin, target, &|| false)
            .unwrap(),
        Some(target)
    );
    let tree = ResourceNode::starting(TileCoord::new(32, 5), ResourceKind::Wood).unwrap();
    overlay.insert_starting_resource(&generator, tree).unwrap();
    assert_eq!(
        generator
            .navigation_destination(&overlay, origin, target, &|| false)
            .unwrap(),
        Some(TileCoord::new(31, 20))
    );
    overlay
        .deplete(&generator, tree.id, tree.initial_amount)
        .unwrap();
    let restored =
        ResourceOverlay::from_snapshot(&overlay.snapshot([7; 32]), [7; 32], &generator, &|| false)
            .unwrap();
    assert_eq!(overlay, restored);
    assert_eq!(
        generator
            .navigation_destination(&restored, origin, target, &|| false)
            .unwrap(),
        Some(target)
    );
}

#[test]
fn cancelling_preparation_does_not_publish_partial_land_components() {
    use crate::ResourceOverlay;
    use std::cell::Cell;
    let generator = flat_terrain_with_water_wall(64, 32, 5);
    let overlay = ResourceOverlay::default();
    // Startup only captures collision now. Cancel that publication first,
    // then cancel the deferred terrain work after its original 100 probes.
    let result = generator.prepare_navigation(&overlay, &|| true);
    assert_eq!(result, Err(crate::EnvironmentPageError::Cancelled));
    assert_eq!(
        generator
            .navigation_destination(
                &overlay,
                TileCoord::new(1, 20),
                TileCoord::new(62, 20),
                &|| false
            )
            .unwrap(),
        None
    );
    generator.prepare_navigation(&overlay, &|| false).unwrap();
    let calls = Cell::new(0);
    let result = generator.navigation_destination(
        &overlay,
        TileCoord::new(1, 20),
        TileCoord::new(62, 20),
        &|| {
            calls.set(calls.get() + 1);
            calls.get() > 100
        },
    );
    assert_eq!(result, Err(crate::EnvironmentPageError::Cancelled));
    assert_eq!(
        generator
            .navigation_destination(
                &overlay,
                TileCoord::new(1, 20),
                TileCoord::new(62, 20),
                &|| false
            )
            .unwrap(),
        Some(TileCoord::new(62, 20))
    );
}

mod mapped;

#[test]
fn rebuilt_portals_follow_both_sides_of_a_seam_when_gaps_open_and_close() {
    let generator = flat_terrain_with_water_wall(96, -1, -1);
    let mut overlay = crate::ResourceOverlay::default();
    let wall = aoe_core::TileRect::from_xywh(32, 32, 1, 32);
    let inner = aoe_core::TileRect::from_xywh(31, 32, 1, 15);
    let crossings = |overlay: &crate::ResourceOverlay| {
        let ground = Ground::new(&generator, overlay, &|| false);
        ground
            .build_portals((0, 1))
            .unwrap()
            .portals
            .into_iter()
            .filter(|p| p.cross.x == 32 && p.tile.y == p.cross.y)
            .map(|p| p.cross.y)
            .collect::<Vec<_>>()
    };
    assert_eq!(crossings(&overlay), [47]);
    overlay.add_footprint(wall).unwrap();
    assert!(crossings(&overlay).is_empty());
    overlay.add_footprint(inner).unwrap();
    overlay.remove_footprint(wall);
    assert_eq!(crossings(&overlay), [55]);
    overlay.remove_footprint(inner);
    assert_eq!(crossings(&overlay), [47]);
}
