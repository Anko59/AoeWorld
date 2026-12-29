//! Crossings follow source stations, not evidence cells or chunk boundaries.
use super::*;

fn channel(width: i64) -> Vec<[i64; 7]> {
    vec![[130 * 256, -256, 130 * 256, 258 * 256, width, 0, 259 * 256]]
}

#[test]
fn a_diagonal_medium_river_routes_land_units_through_a_ford() {
    let generator = crossing_with_geometry(
        false,
        false,
        vec![[-256, -256, 258 * 256, 258 * 256, 4 * 256, 0, 367 * 256]],
    );
    let route = crate::find_path(
        &generator,
        TileCoord::new(60, 200),
        TileCoord::new(200, 60),
        (WIDTH * WIDTH) as u32,
    );
    let crate::MovementOutcome::Path(path) = route else {
        panic!("{route:?}");
    };
    assert!(
        path.tiles
            .iter()
            .any(|at| generator.tile_at(*at).unwrap().material == GroundMaterial::Ford)
    );
}

#[test]
fn deep_main_channel_blocks_even_where_a_tributary_has_a_ford() {
    let mut segments = channel(7 * 256);
    segments.push([
        36 * 256,
        119 * 256,
        160 * 256,
        119 * 256,
        4 * 256,
        0,
        124 * 256,
    ]);
    let generator = crossing_with_geometry(false, false, segments);
    for y in 1..WIDTH - 1 {
        let tile = generator.tile_at(TileCoord::new(130, y)).unwrap();
        assert_eq!(tile.water, WaterKind::River);
        assert_ne!(tile.material, GroundMaterial::Ford, "main channel {y}");
        assert!(!tile.passable, "main channel {y}");
    }
    assert_eq!(
        generator
            .tile_at(TileCoord::new(100, 119))
            .unwrap()
            .material,
        GroundMaterial::Ford,
        "tributary station 64 remains a crossing away from the main river"
    );
}
