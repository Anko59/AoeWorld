use super::contacts::{bounds, bucket, triangle_height};
use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

#[wasm_bindgen_test]
fn resource_contacts_follow_tile_changes_and_the_current_scene() {
    let camera = Camera {
        center: [32.0, 32.0],
        zoom: 1.0,
        viewport: [1280.0, 720.0],
        focus_elevation_meters: 0.0,
    };
    let tile = aoe_core::TileCoord::new(32, 32);
    let outside = aoe_core::TileCoord::new(0, 0);
    for level in [0.0, 8.0] {
        let scene = PreparedScene::new(
            camera,
            vec![SceneTerrain {
                position: [32.5, 32.5],
                material: 0,
                appearance: None,
                elevation_meters: level,
                surface: SceneTerrainSurface::flat(level),
            }],
        );
        let expected = scene.height([32.5, 32.5]);
        assert!(expected.is_some());
        let before = scene.resident_bytes();
        {
            let mut heights = scene.resource_heights.borrow_mut();
            assert_eq!(heights.contact(0, tile, &scene), expected);
            assert_eq!(heights.contact(0, tile, &scene), expected);
            assert_eq!(heights.contact(0, outside, &scene), None);
            assert_eq!(heights.contact(0, tile, &scene), expected);
            let bytes = heights.resident_bytes();
            assert_eq!(heights.contact(16_384, tile, &scene), expected);
            assert_eq!(heights.resident_bytes(), bytes);
        }
        assert!(scene.resident_bytes() > before);
    }
}

#[wasm_bindgen_test]
fn unique_contact_keys_preserve_reference_bucket_triangle_order() {
    let terrain = (0..64)
        .flat_map(|y| {
            (0..64).map(move |x| SceneTerrain {
                position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
                material: 0,
                appearance: None,
                elevation_meters: f64::from((x % 4) * 2),
                surface: SceneTerrainSurface::flat(f64::from((x % 4) * 2)),
            })
        })
        .collect();
    let camera = Camera {
        center: [32.0, 32.0],
        zoom: 0.25,
        viewport: [4096.0, 2160.0],
        focus_elevation_meters: 0.0,
    };
    let scene = PreparedScene::new(camera, terrain);
    let mut expected = std::collections::BTreeMap::<_, Vec<_>>::new();
    for (index, triangle) in scene
        .triangles
        .iter()
        .enumerate()
        .filter(|(_, t)| !t.skirt())
    {
        let (min, max) = bounds(triangle);
        for y in bucket(min[1], scene.contacts.width)..=bucket(max[1], scene.contacts.width) {
            for x in bucket(min[0], scene.contacts.width)..=bucket(max[0], scene.contacts.width) {
                expected.entry([x, y]).or_default().push(index);
            }
        }
    }
    assert_eq!(scene.contacts.buckets.len(), expected.len());
    assert!(scene.contacts.buckets.len() <= scene.triangles.len() * 4);
    assert!(
        scene.contacts.buckets.iter().map(Vec::len).sum::<usize>() <= scene.triangles.len() * 4
    );
    for (key, indexes) in expected {
        let slot = scene.contacts.keys.get(key).unwrap();
        assert_eq!(scene.contacts.buckets[slot], indexes);
    }
}

#[wasm_bindgen_test]
fn contacts_in_a_fine_mesh_only_visit_nearby_faces_and_preserve_edge_ties() {
    let terrain = (-8..8)
        .flat_map(|y| {
            (-8..8).map(move |x| SceneTerrain {
                position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
                material: 0,
                appearance: None,
                elevation_meters: 0.0,
                surface: SceneTerrainSurface::flat(0.0),
            })
        })
        .collect();
    let scene = PreparedScene::new(
        Camera {
            center: [0.0; 2],
            zoom: 1.0,
            viewport: [2048.0, 1024.0],
            focus_elevation_meters: 0.0,
        },
        terrain,
    );
    // Two tiles on each axis plus the shared border, two faces per tile.
    assert!(
        scene
            .contacts
            .buckets
            .iter()
            .all(|indices| indices.len() <= 18)
    );
    for y in -6..=6 {
        for x in -6..=6 {
            let point = [f64::from(x) * 0.5, f64::from(y) * 0.5];
            let expected = scene
                .triangles
                .iter()
                .filter(|t| !t.skirt())
                .find_map(|t| triangle_height(t.points.map(|p| p.world), point));
            assert!(expected.is_some());
            assert_eq!(scene.height(point), expected);
        }
    }
}

#[wasm_bindgen_test]
fn contacts_follow_projected_coarse_triangles_instead_of_fine_height() {
    let terrain = (0..128)
        .flat_map(|y| {
            (0..128).map(move |x| SceneTerrain {
                position: [f64::from(x) + 0.5, f64::from(y) + 0.5],
                material: 0,
                appearance: None,
                elevation_meters: f64::from((x % 4) * 2),
                surface: SceneTerrainSurface {
                    corner_game_height_levels: [(x % 4 * 2) as i16; 4],
                    kind: 0,
                    triangulation: 0,
                    water: 0,
                },
            })
        })
        .collect();
    let camera = Camera {
        center: [64.0, 64.0],
        zoom: 0.25,
        viewport: [4096.0, 2160.0],
        focus_elevation_meters: 0.0,
    };
    let scene = PreparedScene::new(camera, terrain);
    let mut checked = 0;
    let mut changed = false;
    for triangle in scene.triangles.iter().filter(|t| !t.skirt()) {
        let world =
            [0, 1].map(|axis| triangle.points.iter().map(|p| p.world[axis]).sum::<f64>() / 3.0);
        let expected = triangle.points.iter().map(|p| p.world[2]).sum::<f64>() / 3.0;
        assert!((scene.height(world).unwrap() - expected).abs() < 1e-6);
        changed |= (expected - (world[0].floor() % 4.0) * 2.0).abs() > 0.1;
        checked += 1;
    }
    assert!(checked > 100);
    assert!(
        changed,
        "fixture must exercise fine-versus-coarse height disagreement"
    );
    assert!(scene.height([-20.0, -20.0]).is_none());
}
