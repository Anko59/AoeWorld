//! Water depth classes in the shared surface mesh: own sheets, a textured
//! fallback, and borders blended between classes but never across the shore.
use super::*;
use crate::surface_mesh::water_fixture::{self as fixture, DEEP, FORD, MEDIUM, SHALLOW};

fn water(material: u8) -> bool {
    matches!(material, SHALLOW | MEDIUM | DEEP | FORD)
}

fn tile(x: i32, y: i32, material: u8, kind: u8) -> SceneTerrain {
    SceneTerrain {
        appearance: None,
        position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
        material,
        elevation_meters: 0.0,
        surface: SceneTerrainSurface {
            corner_game_height_levels: [0; 4],
            kind: SceneTerrainSurface::PLATEAU,
            triangulation: 0,
            water: kind,
        },
    }
}

#[wasm_bindgen_test]
fn walkable_shallows_use_native_marsh_sheet_with_a_textured_fallback() {
    let art = fixture::art(true);
    let sheet = |art: &GameArt, material| terrain_texture_frame(art, material, [3, 4]).unwrap();
    assert_eq!(sheet(&art, SHALLOW).atlas, art.terrain[5][0].atlas);
    assert_eq!(sheet(&art, MEDIUM).atlas, art.water_depth[0].0[0].atlas);
    assert_eq!(sheet(&art, DEEP).atlas, art.water_depth[1].0[0].atlas);
    assert_eq!(sheet(&art, FORD).atlas, art.water_depth[3].0[0].atlas);
    assert_ne!(
        sheet(&art, FORD).atlas,
        sheet(&art, SHALLOW).atlas,
        "walkable water must be visibly different from blocking shallow water"
    );
    let classes = [SHALLOW, MEDIUM, DEEP].map(|material| sheet(&art, material).atlas);
    for (index, class) in classes.iter().enumerate() {
        assert!(classes[..index].iter().all(|other| other != class));
    }
    let plain = fixture::art(false);
    for material in [SHALLOW, MEDIUM, DEEP, FORD] {
        assert_eq!(sheet(&plain, material).atlas, plain.terrain[5][0].atlas);
    }
}

#[wasm_bindgen_test]
fn water_classes_blend_at_their_borders_but_never_with_land() {
    // Two shallow columns, two deep columns and a ford column over a land row.
    let mut terrain = Vec::new();
    for y in 0..3 {
        for x in 0..5 {
            terrain.push(match (x, y) {
                (_, 2) => tile(x, y, 0, 0),
                (0 | 1, _) => tile(x, y, SHALLOW, 1),
                (2 | 3, _) => tile(x, y, DEEP, 2),
                _ => tile(x, y, FORD, 1),
            });
        }
    }
    let camera = SceneCamera {
        center: [2.5, 1.5],
        zoom: 1.0,
        viewport: [640.0, 480.0],
        focus_elevation_meters: 0.0,
    };
    let mut triangles = projected_surface_triangles(&terrain, camera);
    apply_terrain_textures(&mut triangles, &fixture::art(true));
    let (mut border, mut wet, mut dry) = (0, 0, 0);
    for triangle in triangles.iter().filter(|triangle| !triangle.skirt) {
        let materials = triangle
            .texture_materials
            .expect("flat faces carry materials");
        if water(triangle.material) {
            wet += 1;
            assert_eq!(triangle.tint, 0, "water face is procedurally tinted");
            assert!(triangle.texture_uv.is_some());
            assert!(
                materials.into_iter().all(water),
                "land material {materials:?} on a water face"
            );
            if materials.contains(&SHALLOW) && materials.contains(&DEEP) {
                border += 1;
                assert!(
                    triangle.texture_blend.is_some(),
                    "class border is not blended"
                );
            }
        } else {
            dry += 1;
            assert!(
                !materials.into_iter().any(water),
                "water material {materials:?} on a land face"
            );
        }
    }
    assert!(wet > 0 && dry > 0);
    assert!(border > 0, "no face spans the shallow/deep border");
}

#[wasm_bindgen_test]
fn far_zoom_directory_resolves_every_water_class_to_the_same_sheet_as_near_zoom() {
    use crate::surface_mesh::directory;
    let art = fixture::art(true);
    let mut atlas = fixture::atlas();
    let written = directory::write_terrain_directory(&art, &mut atlas);
    assert_eq!(written, Ok(()));
    for material in [SHALLOW, MEDIUM, DEEP, FORD] {
        let tiled = directory::fixture::frame(&atlas, material, [7, -3]);
        let near = terrain_texture_frame(&art, material, [7, -3]).map(|frame| frame.atlas);
        assert!(
            tiled.is_some() && tiled == near,
            "tiled water material {material}"
        );
    }
}

fn uneven_water_tile(x: i32, y: i32, material: u8, kind: u8, level: f64) -> SceneTerrain {
    SceneTerrain {
        appearance: None,
        position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
        material,
        elevation_meters: level,
        surface: SceneTerrainSurface {
            // Sloped bathymetry spanning several game levels, cliff-graded.
            corner_game_height_levels: [
                (level as i16) + 3,
                (level as i16) - 2,
                (level as i16) - 4,
                (level as i16) + 1,
            ],
            kind: SceneTerrainSurface::CLIFF,
            triangulation: 0,
            water: kind,
        },
    }
}

#[wasm_bindgen_test]
fn deep_and_shallow_water_share_one_flat_plane_without_a_step_face() {
    let camera = SceneCamera {
        center: [1.0, 0.5],
        zoom: 1.0,
        viewport: [256.0, 128.0],
        focus_elevation_meters: 0.0,
    };
    let terrain = [
        uneven_water_tile(0, 0, SHALLOW, 1, 0.0),
        uneven_water_tile(1, 0, DEEP, 2, 0.0),
    ];
    let triangles = projected_surface_triangles(&terrain, camera);
    assert!(
        triangles.iter().all(|triangle| !triangle.skirt),
        "a cliff/step face was drawn between two water tiles"
    );
    for sample in &terrain {
        let tops: Vec<_> = triangles
            .iter()
            .filter(|triangle| {
                !triangle.skirt
                    && triangle.tile == [sample.position[0] as i32, sample.position[1] as i32]
                    && triangle.material == sample.material
            })
            .flat_map(|triangle| triangle.points)
            .collect();
        assert!(!tops.is_empty(), "water tile has no top face");
        assert!(
            tops.iter()
                .all(|point| (point.world[2] - sample.elevation_meters).abs() < f64::EPSILON),
            "water tile is not one flat plane at its surface level: {:?}",
            tops.iter().map(|point| point.world[2]).collect::<Vec<_>>()
        );
    }
}

#[wasm_bindgen_test]
fn a_coast_falls_to_the_water_line_without_a_step_inside_the_water() {
    let camera = SceneCamera {
        center: [1.0, 0.5],
        zoom: 1.0,
        viewport: [256.0, 128.0],
        focus_elevation_meters: 2.0,
    };
    let land = SceneTerrain {
        appearance: None,
        position: [0.5, 0.5],
        material: 3,
        elevation_meters: 4.0,
        surface: SceneTerrainSurface {
            corner_game_height_levels: [4; 4],
            kind: SceneTerrainSurface::PLATEAU,
            triangulation: 0,
            water: 0,
        },
    };
    let terrain = [land, uneven_water_tile(1, 0, DEEP, 2, 0.0)];
    let triangles = projected_surface_triangles(&terrain, camera);
    let skirts: Vec<_> = triangles.iter().filter(|triangle| triangle.skirt).collect();
    assert_eq!(skirts.len(), 2, "the land edge closes once at the coast");
    for skirt in &skirts {
        for point in &skirt.points {
            assert_eq!(point.world[0], 1.0, "coast face leaves the shared edge");
            assert!((0.0..=4.0).contains(&point.world[2]));
        }
    }
    let water_tops: Vec<_> = triangles
        .iter()
        .filter(|triangle| !triangle.skirt && triangle.material == DEEP)
        .flat_map(|triangle| triangle.points)
        .collect();
    assert!(!water_tops.is_empty());
    assert!(
        water_tops
            .iter()
            .all(|point| point.world[2].abs() < f64::EPSILON),
        "water beside the coast is not flat at the water line"
    );
}

#[wasm_bindgen_test]
fn water_mesh_keeps_the_authoritative_surface_height() {
    let camera = SceneCamera {
        center: [0.5, 0.5],
        zoom: 1.0,
        viewport: [256.0, 128.0],
        focus_elevation_meters: 4.0,
    };
    let water = SceneTerrain {
        appearance: None,
        position: [0.5, 0.5],
        material: 5,
        elevation_meters: 0.0,
        surface: SceneTerrainSurface {
            corner_game_height_levels: [4, 4, 4, 4],
            kind: SceneTerrainSurface::PLATEAU,
            triangulation: 0,
            water: 1,
        },
    };
    let triangles = projected_surface_triangles(&[water], camera);
    assert_eq!(triangles.len(), 2);
    assert!(
        triangles
            .iter()
            .flat_map(|triangle| triangle.points)
            .all(|point| { (point.world[2] - 4.0).abs() < f64::EPSILON })
    );
}

#[wasm_bindgen_test]
fn review_water_planes_close_only_shared_steps() {
    use super::shore_tests::{camera, terrain};
    for tile in [[1, 0], [0, 1], [1, 1]] {
        let samples = [terrain([0, 0], 1, 4), terrain(tile, 2, 0)];
        let faces = projected_surface_triangles(&samples, camera());
        for (cell, level) in [([0, 0], 4.), (tile, 0.)] {
            let points: Vec<_> = faces
                .iter()
                .filter(|f| !f.skirt && f.tile == cell)
                .flat_map(|f| f.points)
                .collect();
            assert!(points.iter().all(|p| p.world[2] == level));
            for [dx, dy] in [[0, 0], [1, 0], [1, 1], [0, 1]] {
                let corner = [f64::from(cell[0] + dx), f64::from(cell[1] + dy), level];
                assert!(points.iter().any(|p| p.world == corner));
            }
        }
        let skirts: Vec<_> = faces.iter().filter(|f| f.skirt).collect();
        assert!(skirts.iter().all(|f| !f.pickable && f.material == 5));
        assert_eq!(skirts.len(), if tile == [1, 1] { 0 } else { 2 });
        if tile != [1, 1] {
            for t in [0., 1.] {
                for z in [0., 4.] {
                    let corner = if tile[0] == 1 { [1., t, z] } else { [t, 1., z] };
                    assert!(
                        skirts
                            .iter()
                            .flat_map(|f| f.points)
                            .any(|p| p.world == corner)
                    );
                }
            }
        }
    }
}
