use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

fn flat_chunk(source: &aoe_map::MapChunkGenerator, (x, y): Coordinate) -> CachedChunk {
    let mut chunk = source.landscape_chunk_with_cancel(x, y, &|| false).unwrap();
    for tile in &mut chunk.tiles {
        tile.terrain.surface.corner_game_height_levels = [0; 4];
    }
    CachedChunk::from(chunk)
}

#[wasm_bindgen_test]
async fn a_complete_ground_patch_can_paint_before_material_refinement() {
    let camera = Camera::new([16.0; 2], [128.0; 2]);
    let fixture = PreparedScene::new(camera, vec![]);
    let mut client = super::super::review_tests::client(&fixture).await;
    client.map_content_hash = Some([1; 32]);
    let source = aoe_map::MapChunkGenerator::new([1; 32], 1, 32);
    let chunk = flat_chunk(&source, (0, 0));
    include_chunk_height_bounds(&mut client, &chunk);
    client.terrain_chunks.insert((0, 0), chunk);
    let mut cache = PatchCache::default();
    assert!(cache.advance(&client, camera));
    let base = cache
        .scene(&client)
        .expect("base patch already covers the view");
    assert!(
        cache.patches.get(&(0, 0)).unwrap().dirty,
        "material refinement is still queued"
    );
    let height = base.height(camera.center).unwrap();
    let ahead = Camera {
        center: [20.0; 2],
        ..camera
    };
    assert!(!cache.advance(&client, ahead));
    assert!(
        cache.patches.get(&(0, 0)).unwrap().dirty,
        "panning does not spend the terrain budget on optional refinement"
    );
    assert!(cache.advance(&client, camera));
    assert!(!cache.patches.get(&(0, 0)).unwrap().dirty);
    assert_eq!(
        cache.scene(&client).unwrap().height(camera.center),
        Some(height)
    );
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn unfinished_prefetch_does_not_hold_complete_visible_terrain() {
    let camera = Camera::new([50.0; 2], [320.0; 2]);
    let fixture = PreparedScene::new(camera, vec![]);
    let mut client = super::super::review_tests::client(&fixture).await;
    client.map_content_hash = Some([1; 32]);
    let source = aoe_map::MapChunkGenerator::new([1; 32], 1, 64);
    for key in [(0, 0), (1, 1)] {
        let chunk = flat_chunk(&source, key);
        include_chunk_height_bounds(&mut client, &chunk);
        client.terrain_chunks.insert(key, chunk);
    }
    assert!(heights::resident_may_be_visible(&client, (0, 0)));
    let mut cache = PatchCache::default();
    cache
        .patches
        .insert((1, 1), Patch::build(&client, (1, 1), 1, true));
    let scene = cache.scene(&client).expect("visible patch is ready");
    assert_eq!(scene.height([50.0; 2]), Some(0.0));
    client.camera.center = [16.0; 2];
    assert!(cache.scene(&client).is_none(), "visible patch still blocks");
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn prepares_visible_chunks_over_turns_and_reuses_mesh_when_camera_moves() {
    let camera = Camera {
        center: [96.25; 2],
        zoom: 0.102,
        viewport: [1280.0, 720.0],
        focus_elevation_meters: 0.0,
    };
    let fixture = PreparedScene::new(camera, vec![]);
    let mut client = super::super::review_tests::client(&fixture).await;
    client.map_content_hash = Some([1; 32]);
    client.config.width_tiles = 256;
    client.config.height_tiles = 256;
    let source = aoe_map::MapChunkGenerator::new([1; 32], 1, 256);
    for y in 2..=4 {
        for x in 2..=4 {
            client
                .terrain_chunks
                .insert((x, y), flat_chunk(&source, (x, y)));
        }
    }

    let mut cache = PatchCache::default();
    assert!(cache.advance(&client, camera));
    assert!(cache.patches.len() <= MAX_PREPARATIONS);
    assert!(cache.scene(&client).is_none());

    for _ in 0..2 * client.terrain_chunks.len() {
        cache.advance(&client, camera);
    }
    let before = cache.scene(&client).unwrap();
    assert!(!before.triangles.is_empty());
    let identity = cache.patches.get(&(3, 3)).unwrap().faces.as_ptr();
    client.camera.center[0] += 0.25;
    assert!(!cache.advance(&client, client.camera));
    let after = cache.scene(&client).unwrap();
    assert_eq!(cache.patches.get(&(3, 3)).unwrap().faces.as_ptr(), identity);
    assert_ne!(
        before.triangles[0].points[0].screen,
        after.triangles[0].points[0].screen
    );
    let height = after
        .height(client.camera.center)
        .expect("the camera focuses on visible flat ground");

    // A zoom step changes tessellation. Existing terrain remains usable
    // while the per-turn budget still prevents a complete rebuild.
    let mut zoomed = client.camera;
    zoomed.zoom = 0.19;
    let previous_size = cell_size(client.camera);
    assert_ne!(previous_size, cell_size(zoomed));
    client.camera = zoomed;
    cache.advance(&client, zoomed);
    let zoomed_scene = cache.scene(&client).expect("retained zoom coverage");
    assert_eq!(zoomed_scene.height(zoomed.center), Some(height));
    let retained = cache.patches.get(&(3, 3)).unwrap();
    assert_eq!(retained.size, previous_size);
    assert_eq!(retained.faces.as_ptr(), identity);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn evicted_sources_invalidate_neighboring_patches_without_discarding_them() {
    let camera = Camera::new([32.0, 16.0], [320.0; 2]);
    let fixture = PreparedScene::new(camera, vec![]);
    let mut client = super::super::review_tests::client(&fixture).await;
    let source = aoe_map::MapChunkGenerator::new([1; 32], 1, 64);
    let mut cache = PatchCache {
        size: 1,
        radius: radius(1),
        ..Default::default()
    };
    for key in [(0, 0), (1, 0)] {
        client.terrain_chunks.insert(key, flat_chunk(&source, key));
    }
    for key in [(0, 0), (1, 0)] {
        cache
            .patches
            .insert(key, Patch::build(&client, key, 1, true));
    }
    let neighbor = cache.patches.get(&(1, 0)).unwrap().faces.as_ptr();
    client.terrain_chunks.remove(&(0, 0));
    cache.source_evicted(&client.terrain_chunks);
    assert!(cache.patches.get(&(0, 0)).is_none());
    assert!(cache.patches.get(&(1, 0)).unwrap().dirty);
    assert_eq!(cache.patches.get(&(1, 0)).unwrap().faces.as_ptr(), neighbor);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn sea_level_keeps_coast_closed_and_mixed_cells_at_source_height() {
    use aoe_map::{GroundMaterial, Provenance, SurfaceKind, WaterKind};
    let fixture = PreparedScene::new(Camera::new([16.0; 2], [128.0; 2]), vec![]);
    let mut client = super::super::review_tests::client(&fixture).await;
    let mut chunk = aoe_map::MapChunkGenerator::new([1; 32], 1, 32)
        .landscape_chunk_with_cancel(0, 0, &|| false)
        .unwrap();
    for (i, cell) in chunk.tiles.iter_mut().enumerate() {
        let tile = &mut cell.terrain;
        let x = i % 32;
        tile.surface.kind = SurfaceKind::Plateau;
        tile.surface.corner_game_height_levels = [4; 4];
        tile.water_provenance = Provenance::SourceDerived;
        (tile.water, tile.material) = match x {
            6..=14 => (WaterKind::Ocean, GroundMaterial::Water),
            15 | 16 => (WaterKind::Ocean, GroundMaterial::Shore),
            _ => (WaterKind::None, GroundMaterial::DryGrass),
        };
    }
    client.terrain_chunks.insert((0, 0), chunk.into());
    for size in [1, 2] {
        let patch = Patch::build(&client, (0, 0), size, false);
        assert!(!patch.faces.iter().any(|face| face.skirt()));
        for (x, expected) in [
            (6, 4.0),
            (10, 0.0),
            (16, if size == 1 { 0.0 } else { 4.0 }),
            (17, 4.0),
            (18, 4.0),
        ] {
            let mut seen = false;
            for point in patch.faces.iter().flat_map(|face| &face.points) {
                if point.world[..2] == [f64::from(x), 16.0] {
                    assert_eq!(point.world[2], expected, "size {size}, x {x}");
                    seen = true;
                }
            }
            assert!(seen);
        }
    }
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn a_chunk_keeps_its_dressing_and_tree_heights_until_a_building_lands_on_it() {
    let mut client = super::super::review_tests::picking::fixture(1.0).await;
    let mut building = client.village.buildings[0].clone();
    client.village.buildings.clear();
    client.terrain_chunks = Default::default();
    client.camera = Camera::new([16.0; 2], [1280.0; 2]);
    client.map_content_hash = Some([1; 32]);
    let source = aoe_map::MapChunkGenerator::new([1; 32], 1, 32);
    let mut chunk = source.landscape_chunk_with_cancel(0, 0, &|| false).unwrap();
    chunk.decorations = [[4, 4], [12, 12], [20, 20]]
        .map(|[x, y]| aoe_map::LandscapeDecoration {
            tile: TileCoord::new(x, y),
            family: aoe_map::DecorationFamily::Shrub,
            variant: 0,
            orientation: 0,
        })
        .to_vec();
    client.terrain_chunks.insert((0, 0), chunk.into());
    let mut cache = PatchCache {
        size: 1,
        radius: radius(1),
        ..Default::default()
    };
    cache
        .patches
        .insert((0, 0), Patch::build(&client, (0, 0), 1, true));
    let mesh = cache.patches.get(&(0, 0)).unwrap().mesh.clone();
    let dressing = |cache: &PatchCache, client: &Client| -> Vec<[f64; 2]> {
        let chunk = client.terrain_chunks.get(&(0, 0)).unwrap();
        let kept = cache.dressing(client, chunk).unwrap();
        kept.iter().map(|d| d.position).collect()
    };
    assert_eq!(dressing(&cache, &client).len(), 3);
    let chunk = client.terrain_chunks.get(&(0, 0)).unwrap();
    assert!(chunk.resources().count() > 0);
    assert_eq!(mesh.resources.len(), chunk.resources().count());
    for ((node, _), height) in chunk.resources().zip(&mesh.resources) {
        let at = [f64::from(node.tile.x) + 0.5, f64::from(node.tile.y) + 0.5];
        assert_eq!(*height, mesh.height(at));
    }

    // Another camera draws the very same mesh.
    client.camera.center = [18.0, 15.0];
    let moved = cache.scene(&client).unwrap();
    assert!(Rc::ptr_eq(moved.mesh((0, 0)).unwrap(), &mesh));
    assert_eq!(moved.height([16.0; 2]), mesh.height([16.0; 2]));

    // A building hides the plants under it at once, before its ground is
    // repainted, so also while the camera keeps moving; they return with it.
    building.footprint = TileRect::from_xywh(11, 11, 3, 3);
    building.bridge_span = None;
    let one = std::slice::from_ref(&building);
    foundations::invalidate_changed_patches(&mut cache, &[], one);
    client.village.buildings.push(building.clone());
    assert!(cache.patches.get(&(0, 0)).unwrap().dirty);
    let clear = [[4.5, 4.5], [20.5, 20.5]];
    assert_eq!(dressing(&cache, &client), clear);
    foundations::invalidate_changed_patches(&mut cache, one, &[]);
    client.village.buildings.clear();
    assert_eq!(dressing(&cache, &client).len(), 3);
    client.canvas.remove();
}

#[wasm_bindgen_test]
async fn dressing_just_outside_the_view_is_still_drawn() {
    let mut client = super::super::review_tests::picking::fixture(1.0).await;
    client.village.buildings.clear();
    client.terrain_chunks = Default::default();
    client.map_content_hash = Some([1; 32]);
    let source = aoe_map::MapChunkGenerator::new([1; 32], 1, 32);
    let mut chunk = source.landscape_chunk_with_cancel(0, 0, &|| false).unwrap();
    chunk.decorations = vec![aoe_map::LandscapeDecoration {
        tile: TileCoord::new(0, 0),
        family: aoe_map::DecorationFamily::Shrub,
        variant: 0,
        orientation: 0,
    }];
    client.terrain_chunks.insert((0, 0), chunk.into());
    // The chunk's northern corner lies two tiles below the bottom edge.
    client.camera = Camera::new([0.0; 2], [640.0, 320.0]);
    let edge = 320.0 / 2.0 / (aoe_core::ISO_TILE_HEIGHT * client.camera.zoom);
    client.camera.center = [-edge - 2.0; 2];
    let scene = PreparedScene::new(client.camera, Vec::new());
    assert_eq!(decorations::for_scene(&client, &scene).len(), 1);
    client.canvas.remove();
}
