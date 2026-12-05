//! Capturing collision for retained searches must not rebuild terrain.
//! Complete native static preparation is covered by the snapshot tests.
use super::super::*;
use crate::navigation::long_routes_tests::flat_terrain_with_water_wall;
use std::time::Instant;

#[test]
fn france_sized_collision_snapshot_does_not_rebuild_terrain() {
    chunk_preparation_cost_breakdown();
    let generator = flat_terrain_with_water_wall(16_000, -1, -1);
    let overlay = ResourceOverlay::default();
    let before = generator.walk_cache_usage();
    let probes = std::cell::Cell::new(0);
    generator
        .prepare_navigation(&overlay, &|| {
            probes.set(probes.get() + 1);
            probes.get() > 8
        })
        .expect("collision capture must only publish a snapshot");
    assert_eq!(generator.walk_cache_usage(), before);
    assert!(generator.portal_cache().lock().unwrap().chunks.is_empty());
}

#[test]
fn prepared_navigation_keeps_only_pinned_collision_without_resource_amounts() {
    let generator = MapChunkGenerator::new([3; 32], 1, 128);
    // This checks pinned collision: the first generated node may be nonblocking fish.
    let node = (0..4)
        .flat_map(|y| (0..4).map(move |x| (x, y)))
        .flat_map(|(x, y)| generator.chunk(x, y).unwrap().resources)
        .find(|node| node.object == crate::ObjectKind::Tree)
        .expect("fixture blocking tree");
    let mut overlay = ResourceOverlay::default();
    overlay
        .deplete(&generator, node.id, node.initial_amount - 1)
        .unwrap();
    assert_eq!(overlay.changed_count(), 1);
    generator.prepare_navigation(&overlay, &|| false).unwrap();
    let retained = generator.prepared_navigation(&overlay).unwrap();
    assert_eq!(retained.overlay().changed_count(), 0);
    assert!(retained.overlay().blocks_node(node));

    overlay.deplete(&generator, node.id, 1).unwrap();
    generator.prepare_navigation(&overlay, &|| false).unwrap();
    let refreshed = generator.prepared_navigation(&overlay).unwrap();
    assert_eq!(refreshed.overlay().changed_count(), 0);
    assert!(!refreshed.overlay().blocks_node(node));
    assert!(
        retained.overlay().blocks_node(node),
        "a retained search must keep the collision captured before exhaustion"
    );
}

#[test]
fn a_portal_search_pins_the_same_ground_before_or_after_another_search_refreshes() {
    let generator = flat_terrain_with_water_wall(128, -1, -1);
    let mut ground = ResourceOverlay::default();
    generator.prepare_navigation(&ground, &|| false).unwrap();
    ground
        .add_footprint(aoe_core::TileRect::from_xywh(40, 31, 1, 1))
        .unwrap();
    let origin = TileCoord::new(8, 31);
    let goal = TileCoord::new(96, 31);
    let run = || {
        let mut search = incremental::Search::new(origin, goal, 64);
        let mut remaining = 20_000;
        assert_eq!(
            search.poll_budgeted(&generator, &ground, &mut remaining, &|| false, &|_| false),
            Ok(None)
        );
        let mut hash = blake3::Hasher::new();
        search.update_hash(&mut hash);
        (hash.finalize(), remaining)
    };

    let first = run();
    generator.prepare_navigation(&ground, &|| false).unwrap();
    assert_eq!(first, run());
}

#[test]
fn a_suspended_portal_search_uses_its_pinned_ground_for_endpoint_attachments() {
    let generator = flat_terrain_with_water_wall(128, -1, -1);
    let ground = ResourceOverlay::default();
    generator.prepare_navigation(&ground, &|| false).unwrap();
    let origin = TileCoord::new(8, 31);
    let goal = TileCoord::new(96, 31);
    let mut search = incremental::Search::new(origin, goal, 64);
    assert_eq!(
        search.poll_overlay(&generator, &ground, &mut 1, &|| false),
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
                .poll_overlay(&generator, &changed, &mut 65_536, &|| false)
                .unwrap()
        })
        .expect("the small route finishes");
    assert!(
        matches!(result, HierarchicalOutcome::Path { .. }),
        "{result:?}"
    );
}

#[test]
fn chunk_preparation_cost_breakdown() {
    let cold = MapChunkGenerator::new([7; 32], 7, 64);
    let probes = std::cell::Cell::new(0);
    let started = Instant::now();
    cold.prepare_navigation(&ResourceOverlay::default(), &|| {
        probes.set(probes.get() + 1);
        false
    })
    .unwrap();
    eprintln!(
        "64-tile preparation: {:?}, {} cancellation probes, {} composed chunks",
        started.elapsed(),
        probes.get(),
        cold.walk_cache_usage().1
    );
    let generator = flat_terrain_with_water_wall(256, -1, -1);
    let mut overlay = ResourceOverlay::default();
    // Four border portals, with an interior obstacle forcing real Dijkstra
    // floods rather than the open rectangle's closed-form distance shortcut.
    overlay
        .add_footprint(aoe_core::TileRect::from_xywh(104, 102, 2, 16))
        .unwrap();
    let ground = Ground::new(&generator, &overlay, &|| false);
    let key = (3, 3);
    let started = Instant::now();
    generator.navigation_cells(key, &|| false).unwrap();
    let terrain = started.elapsed();
    let started = Instant::now();
    let grid = grid::Grid::new(&ground, key).unwrap();
    let edges = started.elapsed();
    let started = Instant::now();
    let _ = grid.components();
    let components = started.elapsed();
    let started = Instant::now();
    let chunk = ground.build_portals(key).unwrap();
    assert_eq!(chunk.portals.len(), 4);
    let portals = started.elapsed();
    let started = Instant::now();
    for portal in &chunk.portals {
        let _ = grid.costs(portal.tile, &|| false).unwrap();
    }
    eprintln!(
        "chunk {key:?}, {} portals: terrain={terrain:?}, edges={edges:?}, components={components:?}, portals={portals:?}, floods={:?}",
        chunk.portals.len(),
        started.elapsed()
    );
}

#[test]
fn a_nearby_component_query_only_composes_a_local_corridor() {
    let generator = flat_terrain_with_water_wall(16_000, -1, -1);
    let overlay = ResourceOverlay::default();
    let probes = std::cell::Cell::new(0);
    generator
        .prepare_navigation(&overlay, &|| {
            probes.set(probes.get() + 1);
            probes.get() > 8
        })
        .unwrap();
    let target = TileCoord::new(250, 100);
    assert_eq!(
        generator
            .navigation_destination(&overlay, TileCoord::new(100, 100), target, &|| false)
            .unwrap(),
        Some(target)
    );
    assert!(generator.walk_cache_usage().1 < 64);
    assert!(
        generator
            .portal_cache()
            .lock()
            .unwrap()
            .chunks
            .values()
            .all(|(chunk, _)| chunk.costs.get().is_none()),
        "connectivity does not need any inter-portal floods"
    );
    assert!(matches!(
        hierarchical_route(&generator, TileCoord::new(100, 100), target, 256).unwrap(),
        HierarchicalOutcome::Path { .. }
    ));
    assert!(
        generator
            .portal_cache()
            .lock()
            .unwrap()
            .chunks
            .values()
            .any(|(chunk, _)| chunk.costs.get().is_some()),
        "the first route retains its local costs"
    );
}

#[test]
fn a_blocked_goal_in_a_large_land_mass_still_only_visits_a_local_corridor() {
    let generator = flat_terrain_with_water_wall(16_000, -1, -1);
    let mut overlay = ResourceOverlay::default();
    overlay
        .add_footprint(aoe_core::TileRect::from_xywh(250, 100, 1, 1))
        .unwrap();
    let probes = std::cell::Cell::new(0);
    generator
        .prepare_navigation(&overlay, &|| {
            probes.set(probes.get() + 1);
            probes.get() > 8
        })
        .unwrap();
    assert_eq!(
        generator
            .navigation_destination(
                &overlay,
                TileCoord::new(100, 100),
                TileCoord::new(250, 100),
                &|| false
            )
            .unwrap(),
        Some(TileCoord::new(250, 99))
    );
    assert!(generator.walk_cache_usage().1 < 64);
}

#[test]
fn portal_costs_reuse_the_built_grid_only_for_the_same_snapshot() {
    let generator = flat_terrain_with_water_wall(256, -1, -1);
    let mut overlay = ResourceOverlay::default();
    overlay
        .add_footprint(aoe_core::TileRect::from_xywh(104, 102, 2, 16))
        .unwrap();
    let key = (3, 3);
    let fresh = Ground::new(&generator, &overlay, &|| false)
        .build_portals(key)
        .unwrap();
    Ground::new(&generator, &overlay, &|| false)
        .ensure_costs(key, &fresh)
        .unwrap();
    let ground = Ground::new(&generator, &overlay, &|| false);
    let built = ground.portals(key).unwrap();
    let slot =
        |generator: &MapChunkGenerator| generator.portal_cache().lock().unwrap().grid.is_some();
    assert!(slot(&generator), "the portal build retains its grid");
    // A different snapshot must not take the retained grid.
    let other = ResourceOverlay::default();
    let unrelated = Ground::new(&generator, &other, &|| false)
        .build_portals(key)
        .unwrap();
    Ground::new(&generator, &other, &|| false)
        .ensure_costs(key, &unrelated)
        .unwrap();
    assert!(slot(&generator));
    ground.ensure_costs(key, &built).unwrap();
    assert!(!slot(&generator), "the matching cost matrix consumed it");
    assert_eq!(built.costs.get(), fresh.costs.get());
}

#[test]
fn a_chunk_built_ahead_is_the_one_a_search_would_build() {
    let mut overlay = ResourceOverlay::default();
    // A changed chunk: the static graph does not answer it, the cache does.
    overlay
        .add_footprint(aoe_core::TileRect::from_xywh(104, 102, 2, 16))
        .unwrap();
    let key = (3, 3);
    let generator = flat_terrain_with_water_wall(256, -1, -1);
    prepare_chunk_portals(&generator, &overlay, key).unwrap();
    let ahead = generator
        .portal_cache()
        .lock()
        .unwrap()
        .chunk(key, overlay.navigation_key(key))
        .expect("the chunk is cached");
    let fresh = flat_terrain_with_water_wall(256, -1, -1);
    let built = Ground::new(&fresh, &overlay, &|| false)
        .portals(key)
        .unwrap();
    assert_eq!(ahead.portals, built.portals);
}
