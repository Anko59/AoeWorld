use super::*;
use crate::surface_mesh::directory::fixture;
use crate::{AtlasAddress, BuildingArt};
use std::sync::atomic::{AtomicU64, Ordering};

fn cliff(layer: &WorldLayer) -> bool {
    matches!(layer, WorldLayer::Surface(face) if face.skirt() && face.tint == 13)
}

/// The full painter sort, with the mixing faces of each stretch between two
/// cliffs moved behind its other faces.
fn grouped(layers: &[WorldLayer], packets: Vec<Sprite>) -> Vec<Sprite> {
    let mut result = Vec::new();
    let mut start = 0;
    for end in 0..=layers.len() {
        if end < layers.len() && !cliff(&layers[end]) {
            continue;
        }
        let stretch = &packets[start..end];
        result.extend(stretch.iter().filter(|p| !p.mixes_ground()));
        result.extend(stretch.iter().filter(|p| p.mixes_ground()));
        result.extend(packets.get(end));
        start = end + 1;
    }
    result
}

fn program_changes(packets: &[Sprite]) -> usize {
    packets
        .windows(2)
        .filter(|pair| pair[0].mixes_ground() != pair[1].mixes_ground())
        .count()
}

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
    let expected = grouped(&layers, expected);
    let mut actual = Vec::new();
    // Every call may bring another light, so each has a fog of its own.
    static FOG: AtomicU64 = AtomicU64::new(1);
    let version = FOG.fetch_add(1, Ordering::Relaxed);
    let light = SceneLight { version, at: light };
    plan.append_ground(&mut actual, art, units, camera, origin, light);
    assert!(!actual.is_empty());
    assert_eq!(actual.len(), expected.len());
    for (index, (a, b)) in actual.iter().zip(&expected).enumerate() {
        assert_eq!(bytemuck::bytes_of(a), bytemuck::bytes_of(b), "face {index}");
    }
    bytemuck::cast_slice(&actual).to_vec()
}

#[wasm_bindgen_test]
fn ground_packets_match_full_sort_through_fog_town_farm_and_projection_changes() {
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
    assert!(clear == compare(&plan, &art, &town, camera, 0.0, &|_| 1.0));
    let farm = [test_unit(SceneUnitKind::Farm)];
    art.buildings[5] = vec![art.terrain[0][0]];
    let planted = compare(&plan, &art, &farm, camera, 0.0, &|_| 1.0);
    art.buildings[5][0].atlas.page += 1;
    assert!(planted != compare(&plan, &art, &farm, camera, 0.0, &|_| 1.0));
    camera.viewport[0] *= 2.0;
    compare(&plan, &art, &farm, camera, 4.0, &|_| 1.0);
}

#[wasm_bindgen_test]
fn ground_is_lit_again_only_for_other_fog_or_other_ground() {
    let mut art = fixture::art();
    let mut camera = fixture::camera(0);
    let plan = PreparedTerrain::textured(&art, &fixture::scene(0));
    art.buildings[5] = vec![art.terrain[0][0]];
    let farm = [test_unit(SceneUnitKind::Farm)];
    let asked = std::cell::Cell::new(0);
    let mut frame = |units: &[SceneUnit], camera, version, level: f32| {
        let mut packets = Vec::new();
        asked.set(0);
        let at = |_: [f64; 2]| {
            asked.set(asked.get() + 1);
            level
        };
        let light = SceneLight { version, at: &at };
        plan.append_ground(&mut packets, &art, units, camera, 0.0, light);
        let bytes: Vec<u8> = bytemuck::cast_slice(&packets).to_vec();
        (asked.get(), bytes)
    };
    let corners = 3 * plan.geometry().len();
    let (first, dark) = frame(&[], camera, 1, 0.45);
    assert!(first > 0 && first < corners);
    let (again, same) = frame(&[], camera, 1, 0.45);
    assert_eq!(again, 0);
    assert!(same == dark);
    let (cleared, clear) = frame(&[], camera, 2, 1.0);
    assert_eq!(cleared, first);
    assert!(clear != dark);
    // The marks of the last fog are gone, not added to.
    assert!(frame(&[], camera, 3, 0.45).1 == dark);
    // A new farm or another view repaints the ground under the same fog.
    assert_eq!(frame(&farm, camera, 3, 0.45).0, first);
    camera.viewport[0] *= 2.0;
    assert_eq!(frame(&farm, camera, 3, 0.45).0, first);
}

#[wasm_bindgen_test]
fn flat_ground_samples_each_whole_number_corner_once() {
    let art = fixture::art();
    let face = fixture::scene(0)[0];
    let side = 64;
    let mut faces = Vec::new();
    for y in -side / 2..side / 2 {
        for x in -side / 2..side / 2 {
            for half in [[[0, 0], [1, 0], [1, 1]], [[0, 0], [1, 1], [0, 1]]] {
                let mut next = face;
                for (point, [dx, dy]) in next.points.iter_mut().zip(half) {
                    point.world = [f64::from(x + dx), f64::from(y + dy), 0.0];
                }
                faces.push(next);
            }
        }
    }
    let plan = PreparedTerrain::resolved(faces);
    let asked = std::cell::Cell::new(0);
    let at = |_: [f64; 2]| {
        asked.set(asked.get() + 1);
        0.45
    };
    let light = SceneLight {
        version: 1,
        at: &at,
    };
    plan.append_ground(&mut Vec::new(), &art, &[], fixture::camera(0), 0.0, light);
    assert_eq!(asked.get(), (side + 1) * (side + 1));
}

#[wasm_bindgen_test]
fn fog_corners_in_the_same_slot_keep_their_own_light() {
    let art = fixture::art();
    let camera = fixture::camera(0);
    let mut face = fixture::scene(0)[0];
    // Two nearby points in one slot, then the first again.
    for (point, x) in face.points.iter_mut().zip([0.0, 0.125, 0.0]) {
        point.world = [x, 0.0, 0.0];
    }
    let plan = PreparedTerrain::resolved(vec![face]);
    compare(&plan, &art, &[], camera, 0.0, &|[x, _]| {
        if x == 0.0 { 0.45 } else { 0.9 }
    });
}

#[wasm_bindgen_test]
fn ground_changes_its_program_once_between_two_cliffs() {
    use crate::surface_mesh::mix::fixture;
    let art = fixture::art();
    let camera = fixture::camera(0);
    // Plain and mixing ground by turns, as on a real map.
    let mut faces = fixture::scene(0);
    let packet =
        |face: &ProjectedSurfaceTriangle| crate::web::surface_instance(face, camera.viewport, 0.0);
    let mixing = *faces.iter().find(|f| packet(f).mixes_ground()).unwrap();
    let plain = *faces.iter().find(|f| !packet(f).mixes_ground()).unwrap();
    for (index, face) in faces.iter_mut().enumerate() {
        let points = face.points;
        *face = if index % 2 == 0 { mixing } else { plain };
        face.points = points;
    }
    let count = faces.len();
    for cliffs in [0, 1, 2] {
        for index in 0..cliffs {
            let face = &mut faces[count * (index + 1) / 3];
            *face = plain;
            face.flags = crate::surface_mesh::ProjectedSurfaceTriangle::flags(
                true,
                face.pickable(),
                face.road(),
            );
            face.tint = 13;
        }
        // Resolved faces keep the materials given above.
        let plan = PreparedTerrain::resolved(faces.clone());
        let mut packets = Vec::new();
        plan.append_ground(&mut packets, &art, &[], camera, 0.0, SceneLight::FULL);
        assert_eq!(packets.len(), count);
        assert!(program_changes(&packets) <= 2 * cliffs + 1);
    }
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
    faces[0].flags = crate::surface_mesh::ProjectedSurfaceTriangle::flags(
        true,
        faces[0].pickable(),
        faces[0].road(),
    );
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
