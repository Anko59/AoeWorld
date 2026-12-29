use super::*;
use crate::surface_mesh::directory::fixture;
use crate::{AtlasAddress, BuildingArt, PreparedTerrain, TerrainTopology};

fn camera() -> crate::SceneCamera {
    fixture::camera(0)
}
fn terrain() -> Vec<crate::SceneTerrain> {
    (-8..8)
        .flat_map(|y| {
            (-8..8).map(move |x| crate::SceneTerrain {
                position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
                material: if x < 0 { 0 } else { 2 },
                elevation_meters: 0.0,
                surface: crate::SceneTerrainSurface::flat(0.0),
                appearance: None,
            })
        })
        .collect()
}

#[wasm_bindgen_test]
fn prepared_terrain_batched_materials_match_individual_faces_at_each_density() {
    let mut art = fixture::art();
    let dds = TerrainTopology::Dds {
        size: [1024; 2],
        period: [10; 2],
        level: 0,
    };
    let template = art.terrain[0][0];
    art.terrain_topology[0] = Some(dds);
    art.terrain[0] = (0..dds.dds_frames().expect("valid density levels"))
        .map(|index| GameFrame {
            stream: 1 + index as u32,
            atlas: AtlasAddress {
                page: index as u32,
                ..template.atlas
            },
            ..template
        })
        .collect();
    let tiles = terrain();
    let mut faces = projected_surface_triangles(&tiles, camera());
    assert!(faces.len() > directory::MATERIALS);
    for (index, face) in faces.iter_mut().enumerate() {
        face.material = [0, 2, 6, 9, 13, 16, 19, 255][index % 8];
    }
    for zoom in [0.16, 6.4, 0.16] {
        let view = crate::SceneCamera { zoom, ..camera() };
        let plan = PreparedTerrain::new(&mut art, &tiles, &faces, view);
        if zoom < 1.0 {
            // Level five has one active cell after 16 + 4 + 1 + 1 + 1.
            assert_eq!(plan.required(), [24]);
        } else {
            assert!(plan.required().len() > 1);
        }
        for (mut single, batched) in faces.iter().copied().zip(plan.surfaces(&art)) {
            apply_terrain_textures(std::slice::from_mut(&mut single), &art);
            assert_eq!(format!("{single:?}"), format!("{batched:?}"));
        }
        let away = crate::SceneCamera {
            center: [10000.0; 2],
            ..view
        };
        assert!(scene_terrain_frames(&mut art, &tiles, away).is_empty());
    }
}

#[wasm_bindgen_test]
fn prepared_terrain_keeps_materials_and_demand_across_actor_streaming() {
    let mut art = fixture::art();
    let topology = TerrainTopology::Dds {
        size: [1024; 2],
        period: [10; 2],
        level: 0,
    };
    let mut frame = art.terrain[0][0];
    frame.stream = 1;
    art.terrain[0] = vec![frame; topology.dds_frames().unwrap()];
    art.terrain_topology[0] = Some(topology);
    art.resident = vec![None; 128];
    let terrain = terrain();
    let source = projected_surface_triangles(&terrain, camera());
    let mut expected_ids = crate::scene_terrain_frames(&mut art, &terrain, camera());
    expected_ids.extend(crate::scene_cliff_native_frames(&art, &source));
    let mut expected = source.clone();
    apply_terrain_textures(&mut expected, &art);
    let prepared = PreparedTerrain::new(&mut art, &terrain, &source, camera());
    assert_eq!(prepared.required(), expected_ids);
    assert!(!prepared.required().is_empty());
    assert!(prepared.resident_bytes() >= source.len() * size_of::<ProjectedSurfaceTriangle>());
    // Unrelated native animation traffic must not alter the retained ground.
    for page in [2, 4, 8] {
        art.resident[127] = Some(AtlasAddress {
            page,
            ..AtlasAddress::WHITE
        });
        assert_eq!(
            format!("{:?}", prepared.surfaces(&art).collect::<Vec<_>>()),
            format!("{expected:?}")
        );
        assert_eq!(prepared.required(), expected_ids);
    }
    // A different view gets a new density choice and its own demand.
    let far_camera = crate::SceneCamera {
        center: [10000.0; 2],
        zoom: 0.01,
        ..camera()
    };
    let far_source = projected_surface_triangles(&terrain, far_camera);
    let far = PreparedTerrain::new(&mut art, &terrain, &far_source, far_camera);
    assert!(far.required().is_empty());
}

#[wasm_bindgen_test]
fn prepared_terrain_resolves_streamed_cliffs_after_upload_eviction_and_relocation() {
    let mut art = fixture::art();
    let mut cliff = art.terrain[0][0];
    cliff.stream = 1;
    cliff.size = [256.0; 2];
    art.scenery.cliff_faces = vec![cliff; 25];
    art.environment.push(BuildingArt {
        unit_id: 264,
        footprint: [1.0; 2],
        foundation_material: None,
        parts: Vec::new(),
        construction: Vec::new(),
        states: Vec::new(),
        damage: Vec::new(),
    });
    art.resident = vec![None];
    let terrain = terrain();
    let mut source = projected_surface_triangles(&terrain, camera());
    source[0].flags = crate::surface_mesh::ProjectedSurfaceTriangle::flags(
        true,
        source[0].pickable(),
        source[0].road(),
    );
    source[0].tint = 13;
    let prepared = PreparedTerrain::new(&mut art, &terrain, &source, camera());
    assert!(prepared.required().contains(&1));
    for address in [
        None,
        Some(AtlasAddress::WHITE),
        None,
        Some(AtlasAddress {
            page: 8,
            ..AtlasAddress::WHITE
        }),
    ] {
        art.resident[0] = address;
        let mut expected = source.clone();
        apply_terrain_textures(&mut expected, &art);
        if let Some(address) = address {
            assert_eq!(expected[0].texture_uv.unwrap().page, address.page);
            assert_eq!(expected[0].tint, 0);
        }
        assert_eq!(
            format!("{:?}", prepared.surfaces(&art).collect::<Vec<_>>()),
            format!("{expected:?}")
        );
    }
}

#[wasm_bindgen_test]
fn streamed_cliffs_split_an_opaque_de_interior_across_adjacent_wall_segments() {
    let mut art = fixture::art();
    let frame = art.terrain[0][0];
    art.environment.push(BuildingArt {
        unit_id: 264,
        footprint: [3.0; 2],
        foundation_material: None,
        parts: vec![crate::BuildingPart {
            frame,
            angles: 24,
            animation: Vec::new(),
            frame_rate: 0.0,
            replay_delay: 0.0,
            offset: [0.0; 2],
            depth: 0.0,
        }],
        construction: Vec::new(),
        states: Vec::new(),
        damage: Vec::new(),
    });
    let address = AtlasAddress {
        page: 8,
        uv: [0.25, 0.25, 0.125, 0.125],
    };
    art.scenery.cliff_faces = (1..=24)
        .map(|stream| crate::GameFrame {
            stream,
            size: [256.0; 2],
            ..frame
        })
        .collect();
    art.resident = vec![Some(address); 24];
    let mut wall = projected_surface_triangles(&terrain(), camera())[0];
    wall.flags =
        crate::surface_mesh::ProjectedSurfaceTriangle::flags(true, wall.pickable(), wall.road());
    wall.tint = 13;
    wall.texture_mode = 4;
    let at = |rect: AtlasAddress, axis: usize, uv: f32| rect.uv[axis] + uv * rect.uv[axis + 2];
    for (axis, order, tile, points, boundary) in [
        (
            1,
            2,
            [0, -4],
            [[1., -4., 4.], [1., -3., 4.], [1., -3., 0.]],
            [0.7, 0.3],
        ),
        (
            0,
            4,
            [-4, 0],
            [[-3., 1., 4.], [-4., 1., 4.], [-4., 1., 0.]],
            [0.3, 0.7],
        ),
    ] {
        wall.tile = tile;
        wall.order = order;
        for (point, world) in wall.points.iter_mut().zip(points) {
            point.world = world;
        }
        let mut next = wall;
        next.tile[axis] += 1;
        for point in &mut next.points {
            point.world[axis] += 1.0;
        }
        let mut faces = [wall, next];
        assert_eq!(crate::scene_cliff_native_frames(&art, &faces).len(), 1);
        apply_terrain_textures(&mut faces, &art);
        let [a, b] = faces.map(|face| face.texture_uv.unwrap());
        assert!((at(a, 0, boundary[0]) - at(b, 0, boundary[1])).abs() < 0.000001);
        for rect in [a, b] {
            assert_eq!(rect.page, 8);
            for axis in 0..2 {
                assert!(at(rect, axis, 0.3) > address.uv[axis]);
                assert!(at(rect, axis, 0.7) < address.uv[axis] + address.uv[axis + 2]);
            }
        }
        assert_eq!(
            faces.map(|face| face.points.map(|p| p.world)),
            [wall, next].map(|face| face.points.map(|p| p.world))
        );

        // A coarse face in the last tile of a negative-coordinate repeat
        // must sample only the remaining tile of the authored interior.
        let mut last = wall;
        last.tile[axis] = -1;
        for point in &mut last.points {
            point.world[axis] += 3.0;
        }
        let mut wide = last;
        wide.points[0].world[axis] -= 3.0;
        let mut faces = [last, wide];
        apply_terrain_textures(&mut faces, &art);
        assert!(faces[0].texture_uv.is_some());
        assert_eq!(faces[0].texture_uv, faces[1].texture_uv);
    }
}

#[wasm_bindgen_test]
fn chunk_patches_demand_the_same_frames_as_one_flat_list() {
    let mut art = fixture::art();
    let dds = TerrainTopology::Dds {
        size: [1024; 2],
        period: [10; 2],
        level: 0,
    };
    let template = art.terrain[0][0];
    for (group, first) in [(0, 1), (2, 1000)] {
        art.terrain_topology[group] = Some(dds);
        art.terrain[group] = (0..dds.dds_frames().expect("valid density levels"))
            .map(|index| GameFrame {
                stream: first + index as u32,
                ..template
            })
            .collect();
    }
    let mut tiles = terrain();
    for (index, tile) in tiles.iter_mut().enumerate() {
        tile.elevation_meters = (index % 7) as f64;
    }
    let patches: Vec<_> = tiles
        .chunks(32)
        .map(|rows| std::rc::Rc::new(crate::GroundPatch::new(rows.to_vec())))
        .collect();
    let mut sizes = std::collections::BTreeSet::new();
    // Return to earlier views too: the second visit reads the kept lists.
    for _ in 0..2 {
        for zoom in [0.16, 0.4, 1.0, 3.0, 8.0] {
            for center in [[0.0; 2], [5.0, -6.0], [-9.0, 2.0], [40.0, 40.0]] {
                let view = crate::SceneCamera {
                    zoom,
                    center,
                    ..camera()
                };
                let flat = scene_terrain_frames(&mut art, &tiles, view);
                let shared =
                    scene_terrain_frames(&mut art, crate::SceneGround::Patches(&patches), view);
                assert_eq!(flat, shared, "zoom {zoom}, centre {center:?}");
                sizes.insert(flat.len());
            }
        }
    }
    assert!(
        sizes.len() > 2,
        "the views must ask for different art: {sizes:?}"
    );
    // Other art at the same density must not reuse the old list.
    for frame in &mut art.terrain[0] {
        frame.stream += 5000;
    }
    let view = camera();
    assert_eq!(
        scene_terrain_frames(&mut art, &tiles, view),
        scene_terrain_frames(&mut art, crate::SceneGround::Patches(&patches), view)
    );
}
