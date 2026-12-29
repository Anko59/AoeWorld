use super::*;
use std::collections::BTreeMap;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};

wasm_bindgen_test_configure!(run_in_browser);

fn variable_height_map(side: i32) -> Vec<SceneTerrain> {
    let vertex_height = |x: i32, y: i32| ((x * 3 + y * 5).rem_euclid(9)) as i16;
    (0..side)
        .flat_map(|y| {
            (0..side).map(move |x| {
                let corners = [
                    vertex_height(x, y),
                    vertex_height(x + 1, y),
                    vertex_height(x + 1, y + 1),
                    vertex_height(x, y + 1),
                ];
                let triangulation = ((x + y) & 1) as u8;
                let elevation_meters = sample_surface_height(corners, triangulation, 0.5, 0.5);
                SceneTerrain {
                    appearance: None,
                    position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
                    material: 0,
                    elevation_meters,
                    surface: SceneTerrainSurface {
                        corner_game_height_levels: corners,
                        kind: SceneTerrainSurface::RAMP,
                        triangulation,
                        water: 0,
                    },
                }
            })
        })
        .collect()
}

#[wasm_bindgen_test]
fn terrain_visibility_is_projected_once_across_detail_retries() {
    let terrain = variable_height_map(256);
    let camera = SceneCamera {
        center: [128.0; 2],
        zoom: 0.102,
        viewport: [1280.0, 720.0],
        focus_elevation_meters: 4.0,
    };
    VISIBILITY_CHECKS.set(0);
    let triangles = projected_surface_triangles(&terrain, camera);
    assert!(triangles.iter().any(|face| face.mode() == directory::TILED));
    assert_eq!(VISIBILITY_CHECKS.get(), terrain.len());
}

#[wasm_bindgen_test]
fn adjacent_farm_states_retain_both_nine_tile_footprints_at_sprite_zoom_steps() {
    let mut terrain = variable_height_map(256);
    for tile in &mut terrain {
        tile.elevation_meters = 0.0;
        tile.surface = SceneTerrainSurface::flat(0.0);
        let [x, y] = tile_key(tile.position);
        if (126..129).contains(&x) && (125..128).contains(&y) {
            tile.material = 17;
        } else if (129..132).contains(&x) && (125..128).contains(&y) {
            tile.material = 19;
        }
    }
    for zoom in [1.0, 0.5, 0.25, 0.15, 0.105] {
        let faces = projected_surface_triangles(
            &terrain,
            SceneCamera {
                center: [128.0; 2],
                zoom,
                viewport: [1280.0, 720.0],
                focus_elevation_meters: 0.0,
            },
        );
        for (material, left) in [(17, 126), (19, 129)] {
            let mut area = 0.0;
            for face in faces.iter().filter(|face| face.material == material) {
                assert!((left..left + 3).contains(&face.texture_tile[0]));
                assert!((125..128).contains(&face.texture_tile[1]));
                assert!(face.points.iter().all(|p| {
                    (f64::from(left)..=f64::from(left + 3)).contains(&p.world[0])
                        && (125.0..=128.0).contains(&p.world[1])
                }));
                let [a, b, c] = face.points.map(|p| p.world);
                area += ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0;
            }
            assert_eq!(area, 9.0, "zoom {zoom}, farm material {material}");
        }
        assert!(faces.len() <= MAX_SURFACE_TRIANGLES);
    }
}

#[wasm_bindgen_test]
fn elevated_variable_lod_covers_view_and_uses_shared_coarse_corners() {
    let camera = SceneCamera {
        center: [256.0, 256.0],
        zoom: 0.25,
        viewport: [4_096.0, 2_160.0],
        focus_elevation_meters: 4.0,
    };
    let projection = Camera {
        center: camera.center,
        zoom: camera.zoom,
        viewport: camera.viewport,
        focus_elevation_meters: camera.focus_elevation_meters,
    };
    let terrain = variable_height_map(512);
    let visible_count = terrain
        .iter()
        .filter(|sample| {
            let tile = tile_key(sample.position);
            fine_tile_visible(&projection, **sample, tile, camera.viewport)
        })
        .count();
    assert!(visible_count > MAX_SURFACE_TILES);

    let triangles = projected_surface_triangles(&terrain, camera);
    let top = triangles
        .iter()
        .filter(|triangle| !triangle.skirt())
        .collect::<Vec<_>>();
    let cell_count = top
        .iter()
        .map(|triangle| triangle.tile)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    assert!(cell_count <= MAX_SURFACE_TILES);
    assert!(cell_count < visible_count);

    let mut vertex_heights = std::collections::BTreeMap::new();
    for triangle in &top {
        for point in triangle.points {
            let key = (point.world[0].round() as i32, point.world[1].round() as i32);
            if let Some(previous) = vertex_heights.insert(key, point.world[2]) {
                assert!((previous - point.world[2]).abs() < f64::EPSILON);
            }
        }
    }
    assert!(vertex_heights.values().any(|height| *height > 0.0));
    for y in (96..camera.viewport[1] as usize - 96).step_by(192) {
        for x in (96..camera.viewport[0] as usize - 96).step_by(192) {
            let screen = ScreenPoint {
                x: x as f64,
                y: y as f64,
            };
            assert!(
                top.iter()
                    .any(|triangle| barycentric(triangle.points, screen).is_some()),
                "raised map LOD left a terrain hole at {x},{y}"
            );
        }
    }
}

#[wasm_bindgen_test]
fn authoritative_zero_corners_do_not_create_a_fake_cliff_skirt() {
    let camera = SceneCamera {
        center: [1.0, 0.5],
        zoom: 1.0,
        viewport: [256.0, 128.0],
        focus_elevation_meters: 0.0,
    };
    let cliff = |position, elevation_meters| SceneTerrain {
        appearance: None,
        position,
        material: 4,
        elevation_meters,
        surface: SceneTerrainSurface {
            corner_game_height_levels: [0; 4],
            kind: SceneTerrainSurface::CLIFF,
            triangulation: 0,
            water: 0,
        },
    };
    let triangles =
        projected_surface_triangles(&[cliff([0.5, 0.5], 8.0), cliff([1.5, 0.5], 0.0)], camera);
    assert_eq!(triangles.len(), 4);
    assert!(triangles.iter().all(|triangle| !triangle.skirt()));
}

#[wasm_bindgen_test]
fn a_frontmost_cliff_does_not_cancel_pickable_ground_behind_it() {
    let camera = SceneCamera {
        center: [1.0, 1.0],
        zoom: 1.0,
        viewport: [256.0, 128.0],
        focus_elevation_meters: 0.0,
    };
    let ground = SceneTerrain {
        appearance: None,
        position: [0.5, 0.5],
        material: 0,
        elevation_meters: 0.0,
        surface: SceneTerrainSurface::flat(0.0),
    };
    let cliff = SceneTerrain {
        appearance: None,
        position: [1.5, 1.5],
        material: 4,
        elevation_meters: 2.0,
        surface: SceneTerrainSurface {
            corner_game_height_levels: [2; 4],
            kind: SceneTerrainSurface::CLIFF,
            triangulation: 0,
            water: 0,
        },
    };
    let triangles = projected_surface_triangles(&[ground, cliff], camera);
    assert_eq!(
        super::super::pick_surface_point(&triangles, ScreenPoint { x: 128.0, y: 32.0 }),
        Some([0.5, 0.5])
    );
}

#[wasm_bindgen_test]
fn desktop_minimum_zoom_keeps_source_shores_and_elevations() {
    let terrain = variable_height_map(256);
    for viewport in [[1280.0, 720.0], [1920.0, 1080.0]] {
        let triangles = projected_surface_triangles(
            &terrain,
            SceneCamera {
                center: [128.0, 128.0],
                zoom: 0.25,
                viewport,
                focus_elevation_meters: 4.0,
            },
        );
        assert!(triangles.len() <= MAX_SURFACE_TRIANGLES);
        for face in triangles.iter().filter(|t| !t.skirt()) {
            let sample = &terrain[(face.tile[1] * 256 + face.tile[0]) as usize];
            for point in face.points {
                assert!((point.world[0] - f64::from(face.tile[0])).abs() <= 1.0);
                assert!((point.world[1] - f64::from(face.tile[1])).abs() <= 1.0);
                let expected = sample_surface_height(
                    sample.surface.corner_game_height_levels,
                    sample.surface.triangulation,
                    point.world[0] - f64::from(face.tile[0]),
                    point.world[1] - f64::from(face.tile[1]),
                );
                assert_eq!(
                    point.world[2], expected,
                    "source elevation changed at minimum zoom"
                );
            }
        }
    }
}

#[wasm_bindgen_test]
fn minimum_zoom_keeps_the_previous_levels_jagged_shore_and_ground_sheet() {
    let mut terrain = variable_height_map(256);
    for sample in &mut terrain {
        let [x, y] = sample.position.map(|v| v.floor() as i32);
        if x < 128 + (y % 7) - 3 {
            sample.material = 5;
            sample.surface = SceneTerrainSurface::flat(2.0);
            sample.surface.water = 1;
        }
    }
    for zoom in [0.25, 0.5] {
        let triangles = projected_surface_triangles(
            &terrain,
            SceneCamera {
                center: [128.0, 128.0],
                zoom,
                viewport: [1280.0, 720.0],
                focus_elevation_meters: 4.0,
            },
        );
        assert!(!triangles.is_empty());
        assert!(triangles.len() <= MAX_SURFACE_TRIANGLES);
        let mut shore = 0;
        for face in triangles.iter().filter(|face| !face.skirt()) {
            let sample = &terrain[(face.tile[1] * 256 + face.tile[0]) as usize];
            assert_eq!(face.material, sample.material);
            for point in face.points {
                let local = [
                    point.world[0] - f64::from(face.tile[0]),
                    point.world[1] - f64::from(face.tile[1]),
                ];
                assert!(local.into_iter().all(|v| (0.0..=1.0).contains(&v)));
                assert_eq!(
                    point.world[2],
                    sample_surface_height(
                        sample.surface.corner_game_height_levels,
                        sample.surface.triangulation,
                        local[0],
                        local[1]
                    )
                );
            }
            shore += usize::from(sample.surface.water != 0);
        }
        assert!(shore > 100);
    }
}

#[wasm_bindgen_test]
fn adjacent_prepared_patches_share_world_heights_and_project_to_the_new_camera() {
    let terrain = variable_height_map(96);
    let patches = [[0, 32], [32, 64]].map(|[lo, hi]| {
        let faces =
            chunk_surface_triangles(&terrain, TileRect::from_xywh(lo, 32, hi - lo, 32), 4, true);
        assert!(!faces.is_empty());
        assert!(faces.iter().all(|face| (lo..hi).contains(&face.tile[0])));
        faces
    });
    fn seam(faces: &[ProjectedSurfaceTriangle]) -> BTreeMap<i32, f64> {
        faces
            .iter()
            .flat_map(|face| face.points)
            .filter(|point| point.world[0] == 32.0)
            .map(|point| (point.world[1] as i32, point.world[2]))
            .collect()
    }
    let east = seam(&patches[0]);
    assert!(east.len() > 2);
    assert_eq!(east, seam(&patches[1]));

    let mut triangle = patches[0][0];
    let camera = Camera {
        center: [31.25, 41.0],
        viewport: [1280.0, 720.0],
        zoom: 0.102,
        focus_elevation_meters: 8.0,
    };
    triangle.project_to(camera);
    for point in triangle.points {
        let [x, y, z] = point.world;
        assert_eq!(point.screen, camera.world_to_screen_at_height([x, y], z));
    }
}

#[wasm_bindgen_test]
fn streamed_unit_faces_keep_the_source_river_until_refinement() {
    let mut terrain = variable_height_map(8);
    for tile in &mut terrain {
        tile.elevation_meters = 0.0;
        tile.surface = SceneTerrainSurface::flat(0.0);
        tile.appearance = Some(crate::SceneTerrainAppearance {
            road: 0,
            palette: 5,
            canopy_strength: 0,
            floor_strength: 0,
            exposure: 0,
            height_band: 0,
        });
        // A one-tile river occupies only part of each coarse cell.
        if tile_key(tile.position)[0] == 3 {
            tile.material = 11;
            tile.surface.water = 3;
        }
    }
    let region = aoe_core::TileRect::from_xywh(0, 0, 8, 8);
    for (size, refined) in [(2, false), (2, true), (4, false), (4, true)] {
        let faces = chunk_surface_triangles(&terrain, region, size, refined);
        let mut river_faces = 0;
        for face in faces.iter().filter(|face| !face.skirt()) {
            let [x, _] = face.texture_tile;
            assert_eq!(
                appearance::water_material(face.material),
                x == 3,
                "river faces follow source tiles regardless of refinement: {:?}",
                face.texture_tile
            );
            river_faces += usize::from(x == 3);
        }
        assert_eq!(
            river_faces, 16,
            "both faces of every river tile remain visible"
        );
    }
}

#[wasm_bindgen_test]
fn narrow_roads_keep_their_tiles_through_every_chunk_group_and_offset() {
    let mut terrain = variable_height_map(32);
    let region = TileRect::from_xywh(0, 0, 32, 32);
    for size in [1, 2, 4, 8, 16, 32] {
        for offset in 0..size {
            let road =
                |[x, y]: [i32; 2]| x == offset || y == offset || (x - y).rem_euclid(32) == offset;
            for tile in &mut terrain {
                let at = tile_key(tile.position);
                tile.material = if road(at) {
                    18
                } else if at[0] < 3 && at[1] < 3 {
                    17
                } else {
                    0
                };
            }
            for refined in [false, true] {
                let faces = chunk_surface_triangles(&terrain, region, size, refined);
                assert!(faces.len() <= MAX_SURFACE_TRIANGLES);
                let mut coverage = [[0; 32]; 32];
                for face in faces.iter().filter(|face| !face.skirt()) {
                    if face.material != 18 {
                        assert!(!face.texture_materials.is_some_and(|m| m.contains(&18)));
                        continue;
                    }
                    assert_eq!(face.texture_materials, Some([18; 3]));
                    let [x, y] = face.texture_tile;
                    let end = |axis: usize| {
                        let [a, b, c] = face.points.map(|p| p.world[axis] as i32);
                        a.max(b).max(c)
                    };
                    for row in y..end(1) {
                        for col in x..end(0) {
                            coverage[row as usize][col as usize] += 1;
                        }
                    }
                }
                for tile in &terrain {
                    let [x, y] = tile_key(tile.position);
                    assert_eq!(
                        coverage[y as usize][x as usize],
                        if road([x, y]) { 2 } else { 0 },
                        "size {size}, offset {offset}, refined {refined}, tile {x},{y}"
                    );
                }
            }
        }
    }
}

#[wasm_bindgen_test]
fn uniform_ground_pays_for_a_road_without_losing_its_native_tile_frames() {
    let mut terrain = variable_height_map(32);
    for tile in &mut terrain {
        tile.appearance = Some(crate::SceneTerrainAppearance {
            road: 0,
            palette: 0,
            canopy_strength: 0,
            floor_strength: 0,
            exposure: 0,
            height_band: 0,
        });
        if tile_key(tile.position)[0] == 9 {
            tile.material = 18;
        }
    }
    let region = TileRect::from_xywh(0, 0, 32, 32);
    let faces = chunk_surface_triangles(&terrain, region, 4, true);
    // Before boundary refinement a 4x4 cell had four pairs of faces.
    assert!(faces.len() <= 8 * 8 * 8);
    assert_eq!(faces.iter().filter(|f| f.material == 18).count(), 64);
    let mut plain = faces.iter().filter(|f| f.tile == [16, 16]);
    assert_eq!(plain.clone().count(), 2);
    assert!(plain.all(|f| f.mode() == directory::TILED));
}

#[wasm_bindgen_test]
fn grid_index_rejects_neighbours_before_converting_to_unsigned() {
    let grid = CellGrid {
        min: [4, 8],
        size: 2,
        width: 3,
        height: 2,
    };
    assert_eq!(grid_index(grid, [4, 6]), None);
    assert_eq!(grid_index(grid, [2, 10]), None);
    assert_eq!(grid_index(grid, [8, 10]), Some(5));
}

#[wasm_bindgen_test]
fn a_diagonal_keeps_its_shoulder_and_ground_on_every_sloped_mesh() {
    let mut terrain = variable_height_map(32);
    let region = TileRect::from_xywh(0, 0, 32, 32);
    let links = [33, 64, 128, 257];
    for (n, &road) in links.iter().enumerate() {
        let tile = &mut terrain[15 * 32 + 15 + n % 2 + n / 2 * 32];
        tile.material = 13;
        tile.appearance = Some(crate::SceneTerrainAppearance {
            road,
            canopy_strength: 0,
            floor_strength: 0,
            palette: 0,
            exposure: 0,
            height_band: 0,
        });
    }
    for size in [1, 2, 4, 8, 16, 32] {
        let faces = chunk_surface_triangles(&terrain, region, size, true);
        let mut found = [0; 4];
        for face in faces.iter().filter(|f| f.road() != 0 && !f.skirt()) {
            let [x, y] = face.texture_tile;
            let i = (x - 15 + 2 * (y - 15)) as usize;
            assert_eq!(face.material, 13);
            assert_eq!(face.road(), links[i]);
            found[i] += 1;
        }
        assert_eq!(found, [2; 4]);
    }
}
