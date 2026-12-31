//! A flat transect through sand, shallows and both darker depth classes.
//! Each strip comes from a distinct patch with a complete off-screen halo.
use super::*;
use crate::surface_mesh::{chunk_surface_triangles, mix::coast};
use aoe_core::TileRect;
use wasm_bindgen_test::wasm_bindgen_test;

fn coast_art() -> GameArt {
    let mut art = art();
    art.terrain_topology[0] = Some(crate::TerrainTopology::Dds {
        size: [16; 2],
        period: [8; 2],
        level: 0,
    });
    art.water_depth[0].0 = vec![frame(1)];
    art.water_depth[1].0 = vec![frame(8)];
    art
}

fn transect() -> Vec<SceneTerrain> {
    let mut tiles = shore_terrain();
    for tile in &mut tiles {
        tile.material = match tile.position[0].floor() as i32 {
            ..0 => 2,
            0..=1 => 10,
            2..=3 => 5,
            _ => 11,
        };
        // Include the end of a foundation where the old wet blend stopped.
        if tile.position[0] < 0.0 {
            tile.appearance = None;
        }
    }
    tiles
}

fn strip(tiles: &[SceneTerrain], x: i32) -> Vec<ProjectedSurfaceTriangle> {
    let rect = TileRect::from_xywh(x, 0, 1, 1);
    let mut faces = chunk_surface_triangles(tiles, rect, 1, true);
    let original = faces
        .iter()
        .map(|f| f.points.map(|p| p.world))
        .collect::<Vec<_>>();
    apply_terrain_textures(&mut faces, &coast_art());
    assert_eq!(faces.len(), 2);
    for (face, points) in faces.iter().zip(original) {
        assert_eq!(face.points.map(|p| p.world), points);
        assert_eq!(face.appearance, coast::COAST);
        assert!(face.pickable());
        assert_eq!(face.texture_tile, [x, 0]);
        assert_eq!(face.mix, [0; 6]);
    }
    faces
}

pub(crate) fn scene() -> (Vec<u8>, Vec<ProjectedSurfaceTriangle>) {
    let tiles = transect();
    let mut faces = (-1..=4).flat_map(|x| strip(&tiles, x)).collect::<Vec<_>>();
    for face in &mut faces {
        for p in &mut face.points {
            p.screen.x = 24.5 + 20.0 * p.world[0];
            p.screen.y = 16.0 + 96.0 * p.world[1];
        }
    }
    (atlas_for(&coast_art()), faces)
}

// Wet sand, foam, washed shallows, shallow/medium and medium/deep.
// The three water sheets are blue, ochre and slate in this synthetic atlas.
pub(crate) const PROBES: [[u32; 2]; 5] = [[18, 64], [24, 16], [34, 64], [64, 64], [104, 64]];

pub(crate) fn check(pixels: [[u8; 4]; 5]) {
    assert!(pixels.iter().all(|p| p[3] == 255), "{pixels:?}");
    let [sand, foam, wash, middle, deep] = pixels;
    assert!((133..170).contains(&sand[0]) && sand[2] < 78, "{sand:?}");
    assert!(foam[0] > 200 && foam[1] > 195 && foam[2] > 162, "{foam:?}");
    assert!(wash[1] > 94 && wash[2] >= 185, "{wash:?}");
    assert!(
        (68..111).contains(&middle[0]) && (107..149).contains(&middle[2]),
        "{middle:?}"
    );
    assert!(
        (98..129).contains(&deep[0]) && (89..141).contains(&deep[2]),
        "{deep:?}"
    );
}

#[wasm_bindgen_test]
fn curved_coast_matches_values_and_slopes_across_chunks_in_either_order() {
    let mut tiles = transect();
    let controls = |tiles: &[SceneTerrain], x| {
        let faces = strip(tiles, x);
        let rows = faces[0].texture_blend.unwrap()[1].uv;
        assert_eq!(rows, faces[1].texture_blend.unwrap()[1].uv);
        rows
    };
    for x in 0..=4 {
        let left = controls(&tiles, x - 1);
        let right = controls(&tiles, x);
        tiles.reverse();
        assert_eq!(controls(&tiles, x), right);
        assert_eq!(controls(&tiles, x - 1), left);
        for y in [0.0, 0.375, 1.0] {
            let at = coast::profile(left, [1.0, y]);
            assert_eq!(at, coast::profile(right, [0.0, y]));
            let before = coast::profile(left, [0.99, y]);
            let after = coast::profile(right, [0.01, y]);
            for i in 0..2 {
                assert!((before[i] + after[i] - 2.0 * at[i]).abs() < 0.0002);
            }
        }
    }
}

#[wasm_bindgen_test]
fn curved_coast_rounds_a_corner_but_keeps_a_narrow_channel_and_a_missing_halo() {
    let mut tiles = shore_terrain();
    for tile in &mut tiles {
        let wet = tile.position[0] > 0.0 && tile.position[1] > 0.0;
        tile.material = if wet { 10 } else { 2 };
        tile.surface.water = u8::from(wet);
    }
    let at = |tiles: &[SceneTerrain], p| {
        let rows = strip(tiles, 0)[0].texture_blend.unwrap()[1].uv;
        coast::profile(rows, p)[0]
    };
    assert!(at(&tiles, [0.0, 0.0]) < 0.35);
    assert!(at(&tiles, [0.5, 0.5]) > 0.5);
    for tile in &mut tiles {
        let wet = tile.position[0] == 0.5;
        tile.material = if wet { 10 } else { 2 };
        tile.surface.water = u8::from(wet);
    }
    assert!(at(&tiles, [0.5, 0.5]) > 0.75);
    tiles.retain(|t| t.position != [2.5, 2.5]);
    let mut faces = chunk_surface_triangles(&tiles, TileRect::from_xywh(0, 0, 1, 1), 1, true);
    apply_terrain_textures(&mut faces, &coast_art());
    assert!(faces.iter().all(|f| f.appearance != coast::COAST));
}

#[wasm_bindgen_test]
fn curved_coast_blends_the_outer_grass_and_the_lily_strip_across_patches() {
    let mut tiles = transect();
    for tile in &mut tiles {
        if tile.position[0] < -1.0 {
            tile.material = 0;
        } else if tile.position[0] == 1.5 {
            tile.material = 12;
        }
    }
    let land = strip(&tiles, -1)[0];
    assert_eq!(land.texture_materials.unwrap()[0], 0);
    let masks = |f: ProjectedSurfaceTriangle| f.texture_blend.unwrap()[1].uv[3] as u32;
    let grass = masks(land) >> 9;
    assert_eq!(coast::mask(grass, [0.0, 0.5]), 0.5);
    assert_eq!(coast::mask(grass, [1.0, 0.5]), 0.0);

    let left = masks(strip(&tiles, 0)[0]) & 511;
    let right = masks(strip(&tiles, 1)[0]) & 511;
    for y in [0.0, 0.5, 1.0] {
        assert_eq!(coast::mask(left, [0.0, y]), 0.0);
        assert_eq!(coast::mask(left, [1.0, y]), 0.5);
        assert_eq!(coast::mask(right, [0.0, y]), 0.5);
        assert_eq!(coast::mask(right, [0.5, y]), 0.75);
    }
}

#[wasm_bindgen_test]
fn curved_coast_keeps_a_fields_other_exposed_edges_and_the_original_footprint() {
    let mut tiles = transect();
    let field = tiles
        .iter_mut()
        .find(|t| t.position == [-0.5, 0.5])
        .unwrap();
    field.material = 17;
    let face = strip(&tiles, -1)[0];
    assert_eq!(face.material, 17);
    assert_eq!(face.texture_materials.unwrap()[0], 17);
    let edges = (face.texture_blend.unwrap()[1].uv[3] as u32) >> 9;
    assert_eq!(edges, 15 | 15 << 4 | 1 << 8);
    assert_eq!(landscape::soil(edges, [0.0, 0.5], 0.0), 1.0);
    assert_eq!(landscape::soil(edges, [0.5, 0.5], 0.0), 0.0);
}

#[wasm_bindgen_test]
fn curved_coast_preserves_sand_grass_and_ford_masks_inside_one_packet() {
    let mut tiles = transect();
    for tile in &mut tiles {
        if tile.position[0] < -1.0 {
            tile.material = 0;
        } else if tile.position[0] == -0.5 && tile.position[1] > 1.0 {
            tile.material = 3;
        } else if tile.position[0] == 0.5 {
            tile.material = 12;
        }
    }
    let face = strip(&tiles, -1)[0];
    let packet = crate::web::surface_instance(&face, [128.0; 2], 0.0);
    let masks = packet.terrain_blend[1][3] as u32 | (packet.pages[2] >> 16) << 24;
    assert_eq!(masks & 511, 0b100_100_100);
    assert_eq!((masks >> 9) & 511, 0b001_001_001);
    assert_eq!(masks >> 18, 0b010_000_000);
}
