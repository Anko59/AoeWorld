use super::*;
use aoe_map::{GroundMaterial, Provenance, WaterKind};
use aoe_rendering::{SceneCamera, projected_surface_triangles};

#[wasm_bindgen_test]
fn open_sea_displays_flat_without_skirts_and_preserves_lake_and_gameplay() {
    let chunk = MapChunkGenerator::new([0; 32], 1, 32)
        .landscape_chunk_with_cancel(0, 0, &|| false)
        .unwrap();
    let cell = &chunk.tiles[0];
    let mut terrain = Vec::new();
    for y in 0..2 {
        for x in 0..3 {
            let mut tile = cell.terrain;
            let lake = x == 2;
            let h = (x + 3 * y) as i16 - 4;
            tile.water = if lake {
                WaterKind::Lake
            } else {
                WaterKind::Ocean
            };
            tile.water_provenance = Provenance::SourceDerived;
            tile.material = GroundMaterial::Water;
            tile.passable = false;
            tile.game_height_level = if lake { 6 } else { h };
            tile.surface.corner_game_height_levels = if lake {
                [6; 4]
            } else {
                let mut corners = if x == 1 { [0, 2, 2, 0] } else { [0; 4] };
                corners[[2, 3, 1, 0][(2 * y + x) as usize]] = h;
                corners
            };
            let original = tile;
            let sample =
                terrain_scene_sample(aoe_core::TileCoord::new(x, y), &tile, cell.appearance);
            assert_eq!(tile, original);
            terrain.push(sample);
        }
    }
    let faces = projected_surface_triangles(
        &terrain,
        SceneCamera {
            center: [1.5, 1.0],
            zoom: 1.0,
            viewport: [1024.0; 2],
            focus_elevation_meters: 0.0,
        },
    );
    let mut tops = [0; 3];
    let mut skirts = 0;
    for face in faces {
        if face.skirt() {
            assert_eq!(face.tile[0], 1, "only the lake boundary has a step");
            skirts += 1;
        } else {
            tops[face.tile[0] as usize] += 1;

            for point in face.points {
                let level = if face.tile[0] == 2 {
                    6.0
                } else if point.world[0] == 2.0 {
                    2.0
                } else {
                    0.0
                };
                assert_eq!(point.world[2], level);
            }
        }
    }
    assert_eq!(tops, [4; 3]);
    assert_eq!(skirts, 4);
    assert_eq!(terrain[0].surface.corner_game_height_levels[2], -4);
}
