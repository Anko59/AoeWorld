//! Synthetic mountain art and displayed-vertex coverage, without private pixels.
use super::*;

fn ground(x: i32, y: i32, material: u8) -> SceneTerrain {
    SceneTerrain {
        position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
        material,
        elevation_meters: 4.0,
        surface: SceneTerrainSurface::flat(4.0),
        appearance: Some(crate::SceneTerrainAppearance {
            road: 0,
            floor_strength: 0,
            canopy_strength: 0,
            palette: 5,
            exposure: 0,
            height_band: 4,
        }),
    }
}

fn art() -> GameArt {
    let frame = |group: usize| GameFrame {
        stream: 0,
        atlas: crate::AtlasAddress {
            page: 0,
            uv: [group as f32 / 16.0, 0.0, 0.01, 0.01],
        },
        size: [97.0, 49.0],
        anchor: [0.0; 2],
    };
    let mut art = test_art(frame(0));
    for (group, frames) in art.terrain.iter_mut().enumerate() {
        *frames = vec![frame(group)];
    }
    art
}

#[wasm_bindgen_test]
fn displayed_mountain_vertices_keep_their_ground_cover_on_pure_and_mixed_faces() {
    let art = art();
    // An odd border falls inside a coarse cell, rather than always lining up
    // with the LOD lattice. Both orientations exercise base and overlay faces.
    for (west, east) in [(0, 4), (4, 0), (4, 7), (7, 4)] {
        let terrain = (0..256)
            .flat_map(|y| (0..256).map(move |x| ground(x, y, if x < 65 { west } else { east })))
            .collect::<Vec<_>>();
        for zoom in [1.0, 0.25, 0.12] {
            let camera = SceneCamera {
                center: [65.0, 64.0],
                zoom,
                viewport: if zoom == 1.0 {
                    [1024.0, 768.0]
                } else {
                    [8192.0, 4096.0]
                },
                focus_elevation_meters: 4.0,
            };
            let mut faces = projected_surface_triangles(&terrain, camera);
            assert!(!faces.is_empty());
            if zoom < 1.0 {
                assert!(
                    faces.iter().any(|face| {
                        let xs = face.points.map(|point| point.world[0]);
                        xs.into_iter().fold(f64::MIN, f64::max)
                            - xs.into_iter().fold(f64::MAX, f64::min)
                            > 1.0
                    }),
                    "exercise a coarse displayed patch at zoom {zoom}"
                );
            }
            apply_terrain_textures(&mut faces, &art);
            let mut checked = 0;
            for face in faces.iter().filter(|face| !face.skirt()) {
                for (corner, point) in face.points.iter().enumerate() {
                    let [x, y, _] = point.world;
                    if !(60.0..=70.0).contains(&x) || !(60.0..=68.0).contains(&y) {
                        continue;
                    }
                    checked += 1;
                    let over = if mix::rank(west) > mix::rank(east) {
                        west
                    } else {
                        east
                    };
                    // Four incident source cells: half support on the border,
                    // complete support elsewhere, including unmixed faces.
                    let east_share: u8 = if x < 65.0 {
                        0
                    } else if x == 65.0 {
                        128
                    } else {
                        255
                    };
                    let share = if over == east || east_share == 128 {
                        east_share
                    } else {
                        255 - east_share
                    };
                    let noise = mix::noise([x as i32, y as i32], [0.0; 2]);
                    let expected =
                        mix::weights([f32::from(share) / 255.0, 0.0, 0.0], false, noise)[2];
                    let layers = face.texture_materials.unwrap_or([face.material; 3]);
                    let weights = if face.mix != [0; 6] {
                        mix::weights(
                            [
                                f32::from(face.mix[corner]) / 255.0,
                                f32::from(face.mix[3 + corner]) / 255.0,
                                0.0,
                            ],
                            false,
                            noise,
                        )
                    } else if face.floor_strengths.is_some() {
                        // This fixture has no forest bed. Its ecological path
                        // samples the primary sheet at every displayed vertex.
                        [1.0, 0.0, 0.0]
                    } else if face.texture_blend.is_some() {
                        // The ordinary splat assigns one layer to each vertex.
                        std::array::from_fn(|index| f32::from(u8::from(index == corner)))
                    } else {
                        [1.0, 0.0, 0.0]
                    };
                    let actual: f32 = layers
                        .into_iter()
                        .zip(weights)
                        .filter(|(material, _)| *material == over)
                        .map(|(_, weight)| weight)
                        .sum();
                    assert!(
                        (actual - expected).abs() < 1e-5,
                        "{west}/{east}, zoom {zoom}, vertex {x},{y}, face {:?}/{:?}: cover {actual}, expected {expected}",
                        face.texture_tile,
                        face.order
                    );
                }
            }
            assert!(checked > 0);
            // Correct endpoints alone are insufficient: a coarse face can
            // move the soft band several tiles away from the source border.
            // Probe the actual border, where four incident cells give half
            // coverage, using world coordinates as an affine screen plane.
            for y in 60..68 {
                let world = [65.0, f64::from(y) + 0.25];
                let over = if mix::rank(west) > mix::rank(east) {
                    west
                } else {
                    east
                };
                let noise = mix::noise([65, y], [0.0, 0.25]);
                let expected = mix::weights([128.0 / 255.0, 0.0, 0.0], false, noise)[2];
                let mut hits = 0;
                for face in &faces {
                    let points = face.points.map(|mut point| {
                        point.screen = ScreenPoint {
                            x: point.world[0],
                            y: point.world[1],
                        };
                        point
                    });
                    let Some(bary) = barycentric(
                        points,
                        ScreenPoint {
                            x: world[0],
                            y: world[1],
                        },
                    ) else {
                        continue;
                    };
                    hits += 1;
                    let layers = face.texture_materials.unwrap_or([face.material; 3]);
                    let weights = if face.mix != [0; 6] {
                        let share = (0..3)
                            .map(|corner| f64::from(face.mix[corner]) * bary[corner] / 255.0)
                            .sum::<f64>();
                        mix::weights([share as f32, 0.0, 0.0], false, noise)
                    } else {
                        [1.0, 0.0, 0.0]
                    };
                    let actual: f32 = layers
                        .into_iter()
                        .zip(weights)
                        .filter(|(material, _)| *material == over)
                        .map(|(_, weight)| weight)
                        .sum();
                    assert!(
                        (actual - expected).abs() < 0.03,
                        "{west}/{east}, zoom {zoom}, source border {world:?}: cover {actual}, expected {expected}"
                    );
                }
                assert!(hits > 0);
            }
        }
    }
}

#[wasm_bindgen_test]
fn mountain_rock_draws_its_native_sheet_and_retains_authored_colour() {
    let art = art();
    let selected = terrain_texture_frame(&art, 4, [3, -2]).unwrap();
    assert_eq!(
        selected.atlas, art.terrain[4][0].atlas,
        "native rock must take priority over gravel and dirt detail"
    );
    for source in [[155, 120, 95, 255], [95, 115, 145, 128]] {
        let layer = mix::art_layer(source, 4, 1 | 5 << 1, 0);
        assert_eq!(
            layer,
            source.map(f32::from),
            "warm/cool rock colours and broad authored relief must survive mixing"
        );
    }
    let mut faces = projected_surface_triangles(
        &[ground(0, 0, 4)],
        super::appearance_tests::camera([0.5; 2], 1.0, [256.0, 128.0]),
    );
    apply_terrain_textures(&mut faces, &art);
    assert!(
        faces
            .iter()
            .all(|face| face.texture_uv == Some(selected.atlas) && face.tint <= 3),
        "pure rock must preserve the same native colour as border layers"
    );
}

#[wasm_bindgen_test]
fn native_snow_keeps_soft_ground_art_instead_of_a_white_ice_kernel() {
    let art = art();
    assert_eq!(
        terrain_texture_frame(&art, 7, [3, -2]).unwrap().atlas,
        art.terrain[11][0].atlas
    );
    let source = [230, 235, 240, 128];
    assert_eq!(
        mix::art_layer(source, 7, 1 | 5 << 1, 0),
        source.map(f32::from),
        "native snow's gentle relief must be drawn as authored on mixed faces"
    );
    let mut faces = projected_surface_triangles(
        &[ground(0, 0, 7)],
        super::appearance_tests::camera([0.5; 2], 1.0, [256.0, 128.0]),
    );
    apply_terrain_textures(&mut faces, &art);
    assert!(
        faces.iter().all(|face| face.tint <= 3),
        "pure snow must use the same native ground colour as mixed snow"
    );
}

#[wasm_bindgen_test]
fn native_mountain_tops_keep_authored_colour_on_ramps_and_cliff_cells() {
    let mut art = art();
    art.scenery.cliff_faces = vec![art.terrain[4][0]; 25];
    for material in [4, 7] {
        for kind in [SceneTerrainSurface::RAMP, SceneTerrainSurface::CLIFF] {
            let mut sample = ground(0, 0, material);
            sample.surface.kind = kind;
            sample.surface.corner_game_height_levels = [0, 1, 1, 0];
            for zoom in [1.0, 0.25] {
                let mut faces = projected_surface_triangles(
                    &[sample],
                    super::appearance_tests::camera([0.5; 2], zoom, [256.0, 128.0]),
                );
                let before = faces.clone();
                apply_terrain_textures(&mut faces, &art);
                for (old, face) in before.iter().zip(faces).filter(|(_, face)| !face.skirt()) {
                    assert_eq!(
                        face.tint, 0,
                        "native {material} top must not become a grey or shaded polygon"
                    );
                    assert_eq!(
                        face.texture_uv,
                        Some(terrain_texture_frame(&art, material, [0, 0]).unwrap().atlas)
                    );
                    assert_eq!(face.pickable(), old.pickable());
                    assert_eq!(face.points.map(|p| p.world), old.points.map(|p| p.world));
                }
            }
        }
    }
}

#[wasm_bindgen_test]
fn native_mountain_border_layers_match_unshaded_pure_ground_on_every_face() {
    let word = 1 | 5 << 1;
    for material in [4, 7] {
        for source in [[230, 235, 240, 128], [95, 115, 145, 255]] {
            for tint in 0..=3 {
                let layer = mix::art_layer(source, material, word, tint);
                let actual = landscape::blend([layer; 3], [1.0, 0.0, 0.0], tint, word);
                assert_eq!(
                    actual, source,
                    "mountain {material} layer must not expose the face shading at its border"
                );
            }
        }
    }
}

#[wasm_bindgen_test]
fn steep_faces_stream_cliff_art_without_changing_the_walkable_mesh() {
    let mut art = art();
    art.environment.push(crate::BuildingArt {
        unit_id: 264,
        footprint: [1.0; 2],
        foundation_material: None,
        parts: Vec::new(),
        construction: Vec::new(),
        states: Vec::new(),
        damage: Vec::new(),
    });
    let mut cliff = art.terrain[4][0];
    cliff.size = [256.0; 2];
    cliff.stream = 1;
    art.scenery.cliff_faces = vec![cliff; 25];
    cliff.stream = 2;
    art.scenery.cliff_grounds[0] = vec![cliff; 25];
    let mut snow = art.terrain[11][0];
    snow.stream = 3;
    art.terrain[11] = vec![snow; 5];
    art.terrain_topology[11] = Some(crate::TerrainTopology::Dds {
        size: [256; 2],
        period: [8; 2],
        level: 0,
    });
    art.resident = vec![
        None,
        None,
        Some(crate::AtlasAddress {
            page: 6,
            uv: [0.0, 0.0, 0.125, 0.125],
        }),
    ];
    let camera = super::appearance_tests::camera([0.5; 2], 1.0, [512.0, 512.0]);
    // A resident crop must leave both sides of the grassy foot intact.
    let mut slope = ground(0, 0, 4);
    slope.surface.kind = SceneTerrainSurface::RAMP;
    slope.surface.corner_game_height_levels = [6, 5, 4, 5];
    let mut border = projected_surface_triangles(&[slope, ground(1, 0, 0)], camera);
    art.resident[0] = Some(crate::AtlasAddress::WHITE);
    assert!(
        border
            .iter()
            .any(|f| f.needs_cliff_art() && !f.skirt() && f.mix != [0; 6])
    );
    apply_terrain_textures(&mut border, &art);
    for face in border.iter().filter(|f| !f.skirt()) {
        for (i, p) in face.points.iter().enumerate() {
            if p.world[0] == 1.0 {
                assert_eq!(face.mix[i], 128);
            }
        }
    }
    art.resident[0] = None;
    for (material, stream) in [(4, 1), (7, 2)] {
        for diagonal in [0, 1] {
            let mut sample = ground(0, 0, material);
            sample.surface.kind = SceneTerrainSurface::RAMP;
            sample.surface.triangulation = diagonal;
            sample.surface.corner_game_height_levels = [6, 5, 4, 5];
            for road in [0u16, 33] {
                sample.appearance.as_mut().unwrap().road = road;
                let faces = projected_surface_triangles(&[sample], camera);
                assert_eq!(scene_cliff_native_frames(&art, &faces), vec![stream]);
                let plan = PreparedTerrain::textured(&art, &faces);
                assert_eq!(faces.len(), 2);
                for page in [None, Some(3), None, Some(8)] {
                    art.resident[stream as usize - 1] = page.map(|page| crate::AtlasAddress {
                        page,
                        ..crate::AtlasAddress::WHITE
                    });
                    let resolved = plan.surfaces(&art).collect::<Vec<_>>();
                    assert_eq!(resolved[0].texture_uv, resolved[1].texture_uv);
                    for (source, painted) in faces.iter().zip(resolved) {
                        assert!(painted.pickable() && !painted.skirt());
                        assert_eq!(
                            source.points.map(|p| p.world),
                            painted.points.map(|p| p.world)
                        );
                        assert_eq!(painted.texture_uv.unwrap().page, page.unwrap_or(0));
                        assert!(painted.tint <= 3);
                        if page.is_some() {
                            assert_eq!(painted.mode(), source.mode());
                            assert!(painted.texture_materials.is_none());
                            let ground = painted.texture_blend.unwrap()[0];
                            if material == 7 {
                                assert_eq!(ground.page, 6);
                                assert_eq!(ground.uv[2], 0.125 / 8.0);
                            }
                            let packet =
                                crate::web::surface_instance(&painted, camera.viewport, 0.0);
                            assert_ne!(packet.pages[3] & landscape::INTERPOLATED_FLOOR, 0);
                            if road != 0 {
                                assert_eq!(packet.terrain_blend[1], [0.0, 0.0, 0.0, -33.0]);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[wasm_bindgen_test]
fn backs_low_banks_water_and_footprints_keep_their_ground() {
    let camera = super::appearance_tests::camera([0.5; 2], 1.0, [512.0, 512.0]);
    for (material, water, corners) in [
        (4, 0, [4, 5, 6, 5]),
        (7, 0, [6; 4]),
        (4, 0, [2, 1, 0, 1]),
        (4, 1, [6, 5, 4, 5]),
        (appearance::ROAD, 0, [6, 5, 4, 5]),
        (appearance::FARM_FIELD, 0, [6, 5, 4, 5]),
    ] {
        let mut sample = ground(0, 0, material);
        sample.surface.kind = SceneTerrainSurface::RAMP;
        sample.surface.water = water;
        sample.surface.corner_game_height_levels = corners;
        let faces = projected_surface_triangles(&[sample], camera);
        assert!(faces.iter().any(|face| !face.skirt()));
        assert!(faces.iter().all(|face| !face.needs_cliff_art()));
    }
}

#[wasm_bindgen_test]
fn downhill_band_shares_rock_across_the_ridge_and_fades_at_the_ends() {
    let terrain = (0..4)
        .map(|x| {
            let mut sample = ground(x, 0, 4);
            sample.surface.kind = SceneTerrainSurface::RAMP;
            sample.surface.corner_game_height_levels = [5, 5, 4, 4];
            sample
        })
        .collect::<Vec<_>>();
    let camera = super::appearance_tests::camera([2.0, 0.5], 1.0, [1024.0, 512.0]);
    let faces = projected_surface_triangles(&terrain, camera);
    let mut weights = [None; 5];
    for face in faces.iter().filter(|face| !face.skirt()) {
        for (point, weight) in face.points.iter().zip(face.slope_weights().unwrap()) {
            let at = &mut weights[point.world[0] as usize];
            if let Some(previous) = at.replace(weight) {
                assert_eq!(previous, weight);
            }
        }
    }
    assert!(weights.iter().all(Option::is_some));
    assert!(weights[0] > weights[1] && weights[4] > weights[3]);
}

#[wasm_bindgen_test]
fn missing_cliff_frame_keeps_both_sides_of_the_rock_snow_boundary() {
    let art = art();
    let camera = super::appearance_tests::camera([1.0, 1.0], 1.0, [1024.0, 512.0]);
    for (west, east) in [(4, 7), (7, 4)] {
        let mut terrain = (0..3)
            .flat_map(|y| [ground(0, y, west), ground(1, y, east)])
            .collect::<Vec<_>>();
        terrain[3].surface.kind = SceneTerrainSurface::RAMP;
        terrain[3].surface.corner_game_height_levels = [6, 5, 4, 5];
        let mut faces = projected_surface_triangles(&terrain, camera);
        assert!(
            faces
                .iter()
                .any(|f| f.tile == [1, 1] && f.needs_cliff_art() && !f.skirt())
        );
        apply_terrain_textures(&mut faces, &art);
        let mut checked = [false; 2];
        for face in faces.iter().filter(|f| !f.skirt() && f.tile[1] == 1) {
            for (i, point) in face.points.iter().enumerate() {
                if point.world[0] == 1.0 {
                    assert_eq!(face.mix[i], 128);
                    assert_eq!(face.mode(), directory::TILED);
                    assert!(!face.needs_cliff_art());
                    checked[face.tile[0] as usize] = true;
                }
            }
        }
        assert_eq!(checked, [true; 2]);
    }
}
