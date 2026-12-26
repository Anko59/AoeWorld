//! The drawn mountains of the world map: where they stand, what they block and
//! what the snow around them does.
use super::*;
use crate::{CHUNK_TILES, DecorationFamily, GroundMaterial};

/// A range as high as the Himalaya at a tropical or an alpine latitude.
fn range(height: impl Fn(i32, i32) -> i32) -> MapChunkGenerator {
    let mut terrain = relief(1, 13, height);
    terrain.width_tiles = 192;
    Arc::make_mut(terrain.elevation.as_mut().unwrap()).compression = Ratio::new(1_000, 1).unwrap();
    terrain.with_world_latitudes()
}

fn mountains(generator: &MapChunkGenerator) -> Vec<(TileCoord, u8)> {
    let side = generator.width_tiles / CHUNK_TILES;
    (0..side * side)
        .flat_map(|at| {
            generator
                .landscape_chunk_with_cancel(at % side, at / side, &|| false)
                .unwrap()
                .decorations
        })
        .filter(|d| d.family == DecorationFamily::Mountain)
        .map(|d| (d.tile, d.variant))
        .collect()
}

#[test]
fn mountains_stand_apart_on_the_summits_and_block_their_feet() {
    let generator = range(|_, _| 5_000);
    let found = mountains(&generator);
    assert!(found.len() >= 4, "{} mountains", found.len());
    let open = |at: TileCoord| {
        let blocked = |walkable: bool| generator.sample_base_tile(at).passable && !walkable;
        !generator
            .tile_at(at)
            .is_some_and(|tile| blocked(tile.passable))
    };
    for (i, &(at, piece)) in found.iter().enumerate() {
        // A line of twenty men passes: no loose rock within nine tiles.
        for dy in -9..=9_i32 {
            for dx in -9..=9_i32 {
                let near = TileCoord::new(at.x + dx, at.y + dy);
                assert!(
                    dx.abs().max(dy.abs()) <= 2 || open(near),
                    "{near:?} by {at:?}"
                );
            }
        }
        assert!(piece < 11);
        for &(other, _) in &found[..i] {
            let apart = (at.x - other.x).abs().max((at.y - other.y).abs());
            assert!(
                apart >= 14,
                "{at:?} and {other:?} leave no way between them"
            );
        }
        let top = generator.shaped_height(at.x, at.y, &|| false).unwrap();
        for dy in -2..=2 {
            for dx in -2..=2 {
                let foot = TileCoord::new(at.x + dx, at.y + dy);
                let tile = generator.tile_at(foot).expect("in bounds");
                assert!(!tile.passable, "{foot:?} under {at:?}");
                // Summits are chosen among every second corner.
                if dx % 2 == 0 && dy % 2 == 0 {
                    assert!(generator.shaped_height(foot.x, foot.y, &|| false).unwrap() <= top);
                }
            }
        }
    }
}

#[test]
fn lowlands_carry_no_ridges_and_no_mountains() {
    let generator = range(|_, _| 400);
    assert!(mountains(&generator).is_empty());
    let at = TileCoord::new(90, 90);
    assert_eq!(
        generator.shaped_height(at.x, at.y, &|| false),
        Ok(Some(40_000))
    );
}

#[test]
fn snow_lies_on_the_crests_of_a_high_plateau_and_leaves_its_valleys() {
    let generator = range(|_, _| 5_000);
    // The rows run from pole to pole. Only where the snow line of level ground,
    // twice its height less 2,770 m, lies near this plateau does its shape
    // decide; poleward all is white, and nothing is near the equator.
    // Summed height over the land around, and tiles: snowy, then open or rock.
    let mut land = [(0_i64, 0_i64); 2];
    for cy in 0..6 {
        for cx in 0..6 {
            let chunk = generator
                .landscape_chunk_with_cancel(cx, cy, &|| false)
                .unwrap();
            for tile in &chunk.tiles {
                let line = 2 * generator.snow_line_centimeters(tile.tile) - 277_000;
                if (line - 500_000).abs() > 50_000 {
                    continue;
                }
                let height = |dx: i32, dy: i32| {
                    generator
                        .shaped_height(tile.tile.x + dx, tile.tile.y + dy, &|| false)
                        .unwrap()
                        .unwrap()
                };
                let around = height(8, 0) + height(-8, 0) + height(0, 8) + height(0, -8);
                let bare = usize::from(tile.terrain.material != GroundMaterial::Snow);
                land[bare].0 += height(0, 0) - around / 4;
                land[bare].1 += 1;
            }
        }
    }
    let [(snowy, snow), (open, bare)] = land;
    assert!(snow > 200 && bare > 200, "{snow} snowy, {bare} bare");
    assert!(snowy / snow > open / bare + 50_000, "{land:?}");
}
