use super::*;
use crate::surface_mesh::directory::fixture;
use crate::{AtlasAddress, BuildingArt};

fn compare(
    plan: &PreparedTerrain,
    art: &GameArt,
    units: &[SceneUnit],
    camera: SceneCamera,
    origin: f64,
    light: &dyn Fn([f64; 2]) -> f32,
) -> Vec<u8> {
    let terrain = [SceneTerrain {
        position: [0.5; 2],
        elevation_meters: 0.0,
        surface: SceneTerrainSurface::flat(0.0),
        material: 0,
        appearance: None,
    }];
    let mut layers = direct_world_layers(plan.surfaces(art), art, &terrain, &[], units, camera, 0);
    layers.retain(|layer| matches!(layer, WorldLayer::Surface(_)));
    let mut expected = Vec::new();
    world_layers::pack_world(&mut expected, &layers, camera, origin, false, light);
    let mut actual = Vec::new();
    plan.append_ground(&mut actual, art, units, camera, origin, light);
    assert!(!actual.is_empty());
    assert_eq!(actual.len(), expected.len());
    for (index, (a, b)) in actual.iter().zip(&expected).enumerate() {
        assert_eq!(bytemuck::bytes_of(a), bytemuck::bytes_of(b), "face {index}");
    }
    bytemuck::cast_slice(&actual).to_vec()
}

#[wasm_bindgen_test]
fn ground_packets_match_full_sort_through_fog_wear_farm_and_projection_changes() {
    let mut art = fixture::art();
    let mut camera = fixture::camera(0);
    let mut faces = fixture::scene(0);
    faces.reverse();
    let plan = PreparedTerrain::textured(&art, &faces);
    let before = plan.resident_bytes();
    let clear = compare(&plan, &art, &[], camera, 0.0, &|_| 1.0);
    let warm = plan.resident_bytes();
    assert!(warm >= before + faces.len() * size_of::<Sprite>());
    assert!(
        clear
            != compare(&plan, &art, &[], camera, 0.0, &|[x, _]| if x > 0.0 {
                0.0
            } else {
                0.45
            })
    );
    assert!(clear == compare(&plan, &art, &[], camera, 0.0, &|_| 1.0));
    assert_eq!(plan.resident_bytes(), warm);
    let town = [test_unit(SceneUnitKind::TownCenter)];
    assert!(clear != compare(&plan, &art, &town, camera, 0.0, &|_| 1.0));
    let farm = [test_unit(SceneUnitKind::Farm)];
    art.buildings[5] = vec![art.terrain[0][0]];
    let planted = compare(&plan, &art, &farm, camera, 0.0, &|_| 1.0);
    art.buildings[5][0].atlas.page += 1;
    assert!(planted != compare(&plan, &art, &farm, camera, 0.0, &|_| 1.0));
    camera.viewport[0] *= 2.0;
    compare(&plan, &art, &farm, camera, 4.0, &|_| 1.0);
}

#[wasm_bindgen_test]
fn ground_packets_resolve_cliffs_again_after_eviction_and_relocation() {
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
    let mut faces = fixture::scene(0);
    faces[0].skirt = true;
    faces[0].tint = 13;
    let plan = PreparedTerrain::textured(&art, &faces);
    assert!(plan.streamed(&plan.geometry()[0]));
    let mut prior = Vec::new();
    for page in [None, Some(2), None, Some(8)] {
        art.resident[0] = page.map(|page| AtlasAddress {
            page,
            ..AtlasAddress::WHITE
        });
        let next = compare(&plan, &art, &[], fixture::camera(0), 0.0, &|_| 0.45);
        assert!(prior != next);
        prior = next;
    }
}
