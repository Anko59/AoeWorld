use super::*;
use crate::surface_mesh::terrain_texture_frame;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn terrain_atlas_selection_follows_reviewed_ten_by_ten_neighbor_order() {
    let frames = (0..100)
        .map(|index| GameFrame {
            stream: 0,
            atlas: crate::AtlasAddress {
                page: 0,
                uv: [index as f32, 0.0, 0.01, 0.01],
            },
            size: [97.0, 49.0],
            anchor: [0.0; 2],
        })
        .collect::<Vec<_>>();
    let mut art = test_art(frames[0]);
    art.terrain[0] = frames.clone();
    art.grass.clone_from(&frames);
    art.terrain_topology[0] = Some(crate::TerrainTopology::PeriodicXMajorReversedY {
        columns: 10,
        rows: 10,
    });

    for (tile, expected) in [
        ([0, 0], 0),
        ([1, 0], 10),
        ([0, 1], 9),
        ([9, 9], 91),
        ([-1, -1], 91),
        ([i32::MIN, i32::MIN], 28),
    ] {
        assert_eq!(
            terrain_texture_frame(&art, 0, tile).map(|frame| frame.atlas.uv[0]),
            Some(expected as f32),
            "tile {tile:?} selected the wrong texture frame"
        );
    }
}

#[wasm_bindgen_test]
fn undeclared_hundred_frames_use_coordinate_stable_fallback_not_sheet_inference() {
    let frame = GameFrame {
        stream: 0,
        atlas: crate::AtlasAddress {
            page: 1,
            uv: [0.0; 4],
        },
        size: [97.0, 49.0],
        anchor: [0.0; 2],
    };
    let mut art = test_art(frame);
    art.terrain[0] = (0..100)
        .map(|index| GameFrame {
            stream: 0,
            atlas: crate::AtlasAddress {
                page: 1,
                uv: [index as f32, 0.0, 0.01, 0.01],
            },
            ..frame
        })
        .collect();
    assert_eq!(art.terrain_topology[0], None);
    for (tile, expected) in [([0, 0], 0), ([1, 0], 7), ([0, 1], 13), ([-1, -1], 20)] {
        let selected = terrain_texture_frame(&art, 0, tile).unwrap().atlas;
        assert_eq!(selected.page, 1);
        assert_eq!(selected.uv[0], expected as f32);
        assert_eq!(
            terrain_texture_frame(&art, 0, tile).unwrap().atlas,
            selected
        );
    }
}

#[wasm_bindgen_test]
fn same_uv_different_pages_remain_distinct_terrain_blend_addresses() {
    let frame = GameFrame {
        stream: 0,
        atlas: crate::AtlasAddress {
            page: 0,
            uv: [0.0, 0.0, 0.01, 0.01],
        },
        size: [97.0, 49.0],
        anchor: [0.0; 2],
    };
    let mut art = test_art(frame);
    art.terrain[1][0].atlas.page = 1;
    art.terrain[2][0].atlas.page = 2;
    let sample = SceneTerrain {
        appearance: None,
        position: [0.5; 2],
        material: 0,
        elevation_meters: 0.0,
        surface: SceneTerrainSurface::flat(0.0),
    };
    let camera = SceneCamera {
        center: [0.5; 2],
        zoom: 1.0,
        viewport: [256.0, 128.0],
        focus_elevation_meters: 0.0,
    };
    let mut triangles = projected_surface_triangles(&[sample], camera);
    for triangle in &mut triangles {
        triangle.texture_materials = Some([0, 1, 2]);
    }
    apply_terrain_textures(&mut triangles, &art);
    for triangle in triangles {
        assert_eq!(triangle.texture_uv, Some(frame.atlas));
        assert_eq!(
            triangle.texture_blend,
            Some([art.terrain[1][0].atlas, art.terrain[2][0].atlas])
        );
    }
}

#[wasm_bindgen_test]
fn partial_terrain_variant_sets_vary_on_both_axes() {
    let frames = (0..10)
        .map(|index| GameFrame {
            stream: 0,
            atlas: crate::AtlasAddress {
                page: 0,
                uv: [index as f32, 0.0, 0.01, 0.01],
            },
            size: [97.0, 49.0],
            anchor: [0.0; 2],
        })
        .collect::<Vec<_>>();
    let mut art = test_art(frames[0]);
    art.terrain[1] = frames;
    let origin = terrain_texture_frame(&art, 1, [0, 0]).unwrap().atlas.uv;
    assert_ne!(
        origin,
        terrain_texture_frame(&art, 1, [1, 0]).unwrap().atlas.uv
    );
    assert_ne!(
        origin,
        terrain_texture_frame(&art, 1, [0, 1]).unwrap().atlas.uv
    );
}

#[wasm_bindgen_test]
fn missing_cliff_art_keeps_impassable_cells_visibly_rock_at_both_zooms() {
    let mut terrain = super::appearance_tests::map(32);
    for tile in &mut terrain {
        tile.material = 0;
        tile.surface.kind = SceneTerrainSurface::CLIFF;
    }
    let frame = GameFrame {
        stream: 0,
        atlas: crate::AtlasAddress {
            page: 0,
            uv: [0.2, 0.0, 0.01, 0.01],
        },
        size: [97.0, 49.0],
        anchor: [48.0, 24.0],
    };
    for count in [0, 11] {
        let mut art = test_art(frame);
        art.scenery.cliff_faces = vec![frame; count];
        for zoom in [1.0, 0.64] {
            let mut triangles = projected_surface_triangles(
                &terrain,
                super::appearance_tests::camera([16.0, 16.0], zoom, [1280.0, 720.0]),
            );
            assert!(!triangles.is_empty());
            apply_terrain_textures(&mut triangles, &art);
            apply_terrain_textures(&mut triangles, &art);
            for triangle in triangles {
                assert!(!triangle.pickable());
                assert_eq!(triangle.material, 4);
                assert_eq!(triangle.tint, 12);
                assert_eq!(triangle.texture_uv, Some(frame.atlas));
                assert_eq!(triangle.mix, [0; 6]);
            }
        }
    }
}

#[wasm_bindgen_test]
fn road_ground_draws_the_native_road_and_falls_back_to_dirt() {
    let frame = |page| GameFrame {
        stream: 0,
        atlas: crate::AtlasAddress { page, uv: [0.0; 4] },
        size: [97.0, 49.0],
        anchor: [0.0; 2],
    };
    let mut art = test_art(frame(1));
    art.terrain[2] = vec![frame(2)];
    art.terrain[10] = vec![frame(10)];
    art.water_depth[4] = (vec![frame(24)], None);
    let page = |art: &GameArt, material| {
        crate::surface_mesh::terrain_texture_frame(art, material, [0, 0]).map(|f| f.atlas.page)
    };
    assert_eq!(
        page(&art, 18),
        Some(24),
        "roads use the DE road sheet, not gravel"
    );
    assert_eq!(page(&art, 2), Some(2));
    art.water_depth[4] = (Vec::new(), None);
    assert_eq!(page(&art, 18), Some(2));
}

#[wasm_bindgen_test]
fn a_single_tile_de_road_keeps_its_full_width_at_detailed_zooms() {
    use crate::surface_mesh::mix::fixture;
    let mut terrain = fixture::terrain(0);
    for tile in &mut terrain {
        tile.material = if tile.position[0] == 0.5 { 18 } else { 2 };
    }
    let mut art = fixture::art();
    let mut road = art.terrain[2][0];
    road.atlas.page = 1;
    art.water_depth[4].0.push(road);
    for zoom in [0.1, 0.25, 0.5, 1.0, 3.0] {
        let mut camera = fixture::camera(0);
        camera.zoom = zoom;
        let mut faces = projected_surface_triangles(&terrain, camera);
        apply_terrain_textures(&mut faces, &art);
        let road_faces: Vec<_> = faces
            .iter()
            .filter(|f| f.texture_tile[0] == 0 && !f.skirt())
            .collect();
        assert!(!road_faces.is_empty(), "zoom {zoom}");
        for face in road_faces {
            assert_eq!(face.material, 18, "zoom {zoom}");
            assert_eq!(face.mix, [0; 6], "zoom {zoom}");
            assert_eq!(face.texture_uv, Some(road.atlas), "zoom {zoom}");
        }
    }
}

#[wasm_bindgen_test]
fn terrain_budget_counts_the_padded_colour_plane_of_each_cell() {
    use crate::surface_mesh::streaming::colour_bytes;
    assert_eq!(colour_bytes([1., 1.]), 32 * 32 * 4);
    assert_eq!(colour_bytes([50., 50.]), 64 * 56 * 4);
    assert_eq!(colour_bytes([60., 60.]), 64 * 64 * 4);
    assert_eq!(colour_bytes([61., 61.]), 80 * 72 * 4);
}

#[wasm_bindgen_test]
fn road_packets_leave_dry_grass_canopy_and_mixed_ground_intact() {
    use crate::surface_mesh::mix::fixture;
    for case in [0, 5, 6] {
        let mut terrain = fixture::terrain(case);
        let art = fixture::art();
        let draw = |tiles: &[SceneTerrain]| {
            let mut faces = projected_surface_triangles(tiles, fixture::camera(case));
            for face in &mut faces {
                face.texture_mode = directory::TILED;
            }
            apply_terrain_textures(&mut faces, &art);
            faces
        };
        for tile in &mut terrain {
            let a = tile.appearance.as_mut().unwrap();
            a.palette = 3;
            a.canopy_strength = 630;
            a.floor_strength = 410;
        }
        let base = draw(&terrain);
        for tile in &mut terrain {
            if tile.position == [0.5, 0.5] {
                tile.appearance.as_mut().unwrap().road = 33;
            }
        }
        let marked = draw(&terrain);
        assert_eq!(base.len(), marked.len());
        let mut count = 0;
        for (face, old) in marked.iter().zip(&base) {
            assert_eq!(face.material, old.material);
            assert_eq!(face.appearance, old.appearance);
            assert_eq!(face.mix, old.mix);
            assert_eq!(face.floor_strengths, old.floor_strengths);
            assert_eq!(face.texture_materials, old.texture_materials);
            if face.road() != 0 {
                count += 1;
                let packet = crate::web::surface_instance(face, [128.0; 2], 0.0);
                assert_eq!(packet.pages[0], 1 << 30 | 33 << 19);
            }
        }
        assert_eq!(count, 2);
    }
}
#[wasm_bindgen_test]
fn paving_uses_dirt_then_the_worn_sheet_then_the_original_paving() {
    use crate::surface_mesh::{appearance::road_sheet, mix::fixture};
    let mut art = fixture::art();
    let mut road = art.terrain[2][0];
    road.atlas.page = 1;
    art.water_depth[4].0.push(road);
    let frame = |pattern, art: &GameArt| {
        terrain_texture_frame(art, road_sheet(pattern), [0, 0])
            .unwrap()
            .atlas
            .page
    };
    assert_eq!(frame(1 << 9, &art), 0);
    assert_eq!(frame(2 << 9, &art), 0);
    road.atlas.page = 2;
    art.scenery.worn_road.0.push(road);
    assert_eq!(frame(2 << 9, &art), 2);
    assert_eq!(frame(0, &art), 1);
}

#[wasm_bindgen_test]
fn per_tile_road_links_survive_sparse_and_fully_paved_chunks() {
    use aoe_core::TileRect;
    let mut terrain = crate::surface_mesh::mix::fixture::terrain(0);
    for tile in &mut terrain {
        tile.position = tile.position.map(|p| p + 8.0);
    }
    let region = TileRect::from_xywh(0, 0, 16, 16);
    for offset in 0..=16 {
        for tile in &mut terrain {
            let [x, y] = tile.position.map(|v| v as i32);
            tile.appearance.as_mut().unwrap().road = if offset == 16 {
                31
            } else if (x - y).rem_euclid(16) == offset {
                289
            } else {
                0
            };
        }
        for size in [1, 2, 4, 8, 16] {
            let faces = chunk_surface_triangles(&terrain, region, size, true);
            assert!(faces.len() <= MAX_SURFACE_TRIANGLES);
            let mut covered = [0; 256];
            for face in faces.iter().filter(|f| f.road() != 0 && !f.skirt()) {
                let [x, y] = face.texture_tile.map(|n| n as usize);
                let idx = y * 16 + x;
                assert_eq!(face.road(), terrain[idx].appearance.unwrap().road);
                covered[idx] += 1;
            }
            for (count, tile) in covered.into_iter().zip(&terrain) {
                assert_eq!(
                    count,
                    if tile.appearance.unwrap().road == 0 {
                        0
                    } else {
                        2
                    }
                );
            }
        }
    }
}
