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
fn curved_coast_keeps_causeways_and_islets_above_the_largest_swell() {
    for axis in [Some(0_usize), Some(1), None] {
        let mut tiles = transect();
        for tile in &mut tiles {
            let dry = axis.map_or(tile.position == [0.5; 2], |i| tile.position[i] == 0.5);
            tile.material = if dry { 2 } else { 10 };
            tile.surface.water = u8::from(!dry);
            tile.appearance = None;
        }
        let rows = strip(&tiles, 0)[0].texture_blend.unwrap()[1].uv;
        let mut point = [0.5; 2];
        for along in [0., 0.25, 0.5, 0.75, 1.] {
            if let Some(i) = axis {
                point[1 - i] = along;
            }
            let cover = coast::profile(rows, point)[0];
            assert!(
                cover + 0.071 + 0.047 + 0.021 < 0.42,
                "{axis:?} {point:?} {cover}"
            );
        }
    }
}

#[wasm_bindgen_test]
fn curved_coast_keeps_the_outer_ring_when_water_wraps_two_sides() {
    let mut tiles = shore_terrain();
    for tile in &mut tiles {
        let wet = tile.position.iter().any(|&v| v >= 2.);
        tile.material = if wet { 10 } else { 0 };
        tile.surface.water = u8::from(wet);
    }
    let at = |x| {
        let rect = TileRect::from_xywh(x, 0, 1, 1);
        let mut faces = chunk_surface_triangles(&tiles, rect, 1, true);
        apply_terrain_textures(&mut faces, &coast_art());
        coast::overlay(&faces[0]).unwrap()
    };
    let outer = coast::profile(at(0), [1., 1.]);
    assert!(outer[0] > 0.14);
    assert_eq!(outer, coast::profile(at(1), [0., 1.]));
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

// The outer border of the coast overlay is between pixels 43 and 44.
// A constant dry biome must survive on both sides, down to its litter.
fn bank(case: usize) -> Vec<SceneTerrain> {
    let mut tiles = shore_terrain();
    for tile in &mut tiles {
        if tile.position[0] < 0. {
            tile.material = [6, 0, 7, 4, 8, 9, 18][case];
            let a = tile.appearance.as_mut().unwrap();
            a.palette = match case {
                0 => 1,
                1 => 3,
                _ => 5,
            };
            a.floor_strength = if case == 0 { 1000 } else { 0 };
            a.canopy_strength = a.floor_strength;
        }
    }
    tiles
}

fn bank_faces(case: usize, x: i32) -> Vec<ProjectedSurfaceTriangle> {
    let mut art = coast_art();
    art.terrain[11] = vec![frame(7)];
    let mut faces = chunk_surface_triangles(&bank(case), TileRect::from_xywh(x, 0, 1, 1), 1, true);
    apply_terrain_textures(&mut faces, &art);
    faces
}

pub(crate) fn banks() -> (Vec<u8>, Vec<ProjectedSurfaceTriangle>) {
    let mut art = coast_art();
    art.terrain[11] = vec![frame(7)];
    let mut all = Vec::new();
    for case in 0..4 {
        for x in -2..=0 {
            for mut f in bank_faces(case, x) {
                for p in &mut f.points {
                    p.screen.x = 84. + 40. * p.world[0];
                    p.screen.y = case as f64 * 32. + 32. * p.world[1];
                }
                all.push(f);
            }
        }
    }
    (atlas_for(&art), all)
}

pub(crate) const BANKS: [[u32; 2]; 12] = [
    [43, 16],
    [44, 16],
    [95, 16],
    [43, 48],
    [44, 48],
    [95, 48],
    [43, 80],
    [44, 80],
    [95, 80],
    [43, 112],
    [44, 112],
    [95, 112],
];
pub(crate) fn check_banks(pixels: [[u8; 4]; 12]) {
    for (row, [outer, inner, water]) in pixels.as_chunks::<3>().0.iter().enumerate() {
        assert_eq!(inner[3], 255);
        assert!(
            outer.iter().zip(inner).all(|(a, b)| a.abs_diff(*b) <= 4),
            "{row}: {pixels:?}"
        );
        assert!(
            water[2] > water[0] && water[2] > water[1],
            "{row}: {water:?}"
        );
        match row {
            0 => assert!(inner[0] < 105 && inner[1] < 65, "{inner:?}"),
            1 => assert!(
                inner[0] > 140 && inner[1] > 130 && inner[2] < 80,
                "{inner:?}"
            ),
            2 => assert!(inner[2] > 220, "{inner:?}"),
            _ => assert!(inner[0] > 140 && inner[2] < 110, "{inner:?}"),
        }
    }
}

#[wasm_bindgen_test]
fn curved_coast_keeps_dry_ecology_and_hard_banks_in_the_same_profile() {
    for case in 0..7 {
        let water = bank_faces(case, 0)[0].texture_blend.unwrap()[1].uv;
        for face in bank_faces(case, -1) {
            let overlay = coast::overlay(&face).expect("keep the native bank");
            for y in [0., 0.25, 1.] {
                assert_eq!(
                    coast::profile(overlay, [1., y]),
                    coast::profile(water, [0., y])
                );
            }
            if case == 0 {
                assert!(face.floor_strengths.unwrap().contains(&255));
                assert_eq!(face.appearance & 15, 3);
            }
            if case == 1 {
                assert_eq!(face.texture_materials.unwrap()[0], 1);
                assert_eq!((face.appearance >> 1) & 7, 3);
            }
        }
    }
}

#[wasm_bindgen_test]
fn curved_coast_missing_water_sheet_retains_original_mix() {
    let mut art = coast_art();
    art.terrain[5].clear();
    let mut faces = chunk_surface_triangles(&bank(0), TileRect::from_xywh(-1, 0, 2, 1), 1, true);
    apply_terrain_textures(&mut faces, &art);
    assert!(!faces.is_empty());
    assert!(
        faces
            .iter()
            .all(|face| face.appearance != coast::COAST && coast::overlay(face).is_none())
    );
}

#[wasm_bindgen_test]
fn curved_coast_uniform_open_sea_does_not_stream_shore_depths() {
    let mut art = coast_art();
    let topology = art.terrain_topology[0];
    art.terrain_topology[5] = topology;
    art.terrain[5][0].stream = 301;
    for (i, (frames, t)) in art.water_depth[..2].iter_mut().enumerate() {
        *t = topology;
        frames[0].stream = 302 + i as u32;
    }
    let mut tiles = transect();
    for t in &mut tiles {
        t.material = 11;
        t.surface.water = 1;
    }
    let open = crate::scene_terrain_frames(&mut art, &tiles, camera(0));
    assert!(open.contains(&303));
    assert!(!open.contains(&301) && !open.contains(&302));
    let bank = tiles.iter_mut().find(|t| t.position == [0.5, 0.5]).unwrap();
    bank.material = 2;
    bank.surface.water = 0;
    let edge = crate::scene_terrain_frames(&mut art, &tiles, camera(0));
    assert!([301, 302, 303].iter().all(|id| edge.contains(id)));
    let region = TileRect::from_xywh(0, 0, 4, 4);
    let coarse = chunk_surface_triangles(&tiles, region, 2, false);
    assert!(!coarse.is_empty());
    let plan = crate::surface_mesh::PreparedTerrain::new(&mut art, &tiles, &coarse, camera(0));
    assert!(plan.required().contains(&303));
    assert!(!plan.required().contains(&301) && !plan.required().contains(&302));
}
