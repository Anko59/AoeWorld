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

/// Tile, piece and size of every mountain; the summit of a group has size 0.
fn mountains(generator: &MapChunkGenerator) -> Vec<(TileCoord, u8, u8)> {
    let side = generator.width_tiles / CHUNK_TILES;
    (0..side * side)
        .flat_map(|at| {
            generator
                .landscape_chunk_with_cancel(at % side, at / side, &|| false)
                .unwrap()
                .decorations
        })
        .filter(|d| d.family == DecorationFamily::Mountain)
        .map(|d| (d.tile, d.variant, d.orientation & 3))
        .collect()
}

fn apart(a: TileCoord, b: TileCoord) -> i32 {
    (a.x - b.x).abs().max((a.y - b.y).abs())
}

#[test]
fn mountains_stand_in_groups_on_the_ridges_with_passes_between_them() {
    let generator = range(|_, _| 5_000);
    let found = mountains(&generator);
    let summits: Vec<TileCoord> = found.iter().filter(|m| m.2 == 0).map(|m| m.0).collect();
    assert!(summits.len() >= 2, "{} groups", summits.len());
    let gathered = |summit: TileCoord| found.iter().filter(|m| apart(m.0, summit) <= 6).count();
    assert!(summits.iter().any(|&summit| gathered(summit) >= 4));
    for (i, &summit) in summits.iter().enumerate() {
        for &other in &summits[..i] {
            let way = apart(summit, other);
            assert!(way >= 24, "{summit:?} and {other:?} leave no way");
        }
        // A line of twenty men passes: no loose rock beside the group.
        for dy in -14..=14_i32 {
            for dx in -14..=14_i32 {
                let near = TileCoord::new(summit.x + dx, summit.y + dy);
                let closed = generator.sample_base_tile(near).passable
                    && generator.tile_at(near).is_some_and(|tile| !tile.passable);
                assert!(
                    dx.abs().max(dy.abs()) <= 7 || !closed,
                    "{near:?} by {summit:?}"
                );
            }
        }
        let height = |at: TileCoord| generator.shaped_height(at.x, at.y, &|| false).unwrap();
        assert!(
            found
                .iter()
                .filter(|m| apart(m.0, summit) <= 6)
                .all(|m| height(m.0) <= height(summit)),
            "{summit:?} is not the highest of its group"
        );
    }
    for &(at, piece, size) in &found {
        assert!(piece < 11 && size < 3);
        assert_eq!(summits.iter().filter(|&&s| apart(at, s) <= 6).count(), 1);
        let reach = if size == 0 { 2 } else { 1 };
        for dy in -reach..=reach {
            for dx in -reach..=reach {
                let foot = TileCoord::new(at.x + dx, at.y + dy);
                let tile = generator.tile_at(foot).expect("in bounds");
                assert!(!tile.passable, "{foot:?} under {at:?}");
            }
        }
    }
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

#[test]
fn sculpting_leaves_low_plains_flat_and_breaks_up_high_plateaux() {
    let plain = range(|_, _| 400).with_sculpted_relief();
    let high = range(|_, _| 5_000).with_sculpted_relief();
    let mut low = i32::MAX;
    let mut peak = 0;
    for y in 72..104 {
        for x in 72..104 {
            let at = TileCoord::new(x, y);
            assert_eq!(plain.sculpted_lift(at, 40_000, &|| false).unwrap(), 0);
            let lift = high.sculpted_lift(at, 500_000, &|| false).unwrap();
            assert!((0..=800).contains(&lift));
            low = low.min(lift);
            peak = peak.max(lift);
        }
    }
    assert!(peak - low > 100, "plateau relief was {low} to {peak} cm");
}

#[test]
fn sculpted_corners_belong_to_one_map_and_survive_cache_collisions() {
    let high = range(|x, y| 4_000 + 30 * x - 10 * y).with_sculpted_relief();
    let low = range(|_, _| 100).with_sculpted_relief();
    let read = |map: &MapChunkGenerator, x| map.shaped_height(x, 64, &|| false).unwrap().unwrap();
    let expected = read(&high, 32);
    assert_ne!(expected, read(&low, 32));
    assert_ne!(expected, read(&high, 96));
    assert_eq!(expected, read(&high, 32));
    assert_eq!(
        expected,
        std::thread::spawn(move || read(&high, 32)).join().unwrap()
    );
}

#[test]
fn sculpted_slopes_grow_trees_below_the_exposed_summits() {
    let terrain = range(|x, _| 500 + x * 450).with_sculpted_relief();
    let mut forest = 0;
    let mut bare = 0;
    for y in 1..5 {
        for x in 0..6 {
            let chunk = terrain
                .landscape_chunk_with_cancel(x, y, &|| false)
                .unwrap();
            let trees = chunk
                .resources
                .iter()
                .filter(|r| r.visual_family.is_tree())
                .map(|r| r.node.tile)
                .collect::<std::collections::HashSet<_>>();
            for tile in chunk.tiles {
                let tree = trees.contains(&tile.tile);
                if matches!(
                    tile.terrain.material,
                    GroundMaterial::Rock | GroundMaterial::Snow
                ) {
                    assert!(!tree, "tree on exposed mountain at {:?}", tile.tile);
                    bare += 1;
                } else if tree && tile.terrain.geographic_height_centimeters > 100_000 {
                    forest += 1;
                }
            }
        }
    }
    assert!(
        forest > 0 && bare > 0,
        "{forest} trees on slopes, {bare} exposed tiles"
    );
}

#[test]
fn verified_high_plateau_matches_the_sampled_field() {
    let sampled = range(|_, _| 5_000).with_sculpted_relief();
    let mut verified = range(|_, _| 5_000);
    let field = verified.elevation.take().unwrap();
    verified.elevation = Some(Arc::new(PreparedElevation::verified(
        field.samples_per_axis,
        field.compression,
        field.pages.clone(),
    )));
    let verified = verified.with_sculpted_relief();
    for x in 72..104 {
        let expected = sampled.shaped_height(x, 80, &|| false).unwrap();
        assert!(expected.is_some());
        assert_eq!(verified.shaped_height(x, 80, &|| false).unwrap(), expected);
    }
}

#[test]
fn opposing_extreme_slopes_have_a_bounded_lift() {
    let map = range(|x, y| match (x + y).cmp(&15) {
        std::cmp::Ordering::Less => -21_474_836,
        std::cmp::Ordering::Equal => 5_000,
        std::cmp::Ordering::Greater => 21_474_836,
    })
    .with_sculpted_relief();
    let lift = map
        .sculpted_lift(TileCoord::new(96, 96), 500_000, &|| false)
        .unwrap();
    assert!((0..=800).contains(&lift));
}

#[test]
fn steep_regional_faces_show_rock_below_the_tree_line() {
    let map = relief(1, 13, |x, _| 1_200 + (2 * x - 15) * 900)
        .with_latitude(0, 0)
        .with_sculpted_relief();
    let cover = map
        .ground_cover(
            TileCoord::new(384, 384),
            120_000,
            crate::Biome::Temperate,
            &|| false,
        )
        .unwrap();
    assert!(matches!(cover, Some(crate::terrain::relief::Cover::Rock)));
}

fn forest_edge() -> MapChunkGenerator {
    range(|x, _| 600 + (x - 7).max(0) * 220).with_sculpted_relief()
}

#[test]
fn cancelled_slope_queries_leave_retried_neighbors_like_a_fresh_map() {
    let terrain = forest_edge();
    let at = TileCoord::new(92, 83);
    let expected = std::thread::spawn(move || {
        forest_edge()
            .landscape_point_with_cancel(at, &|| false)
            .unwrap()
    })
    .join()
    .unwrap();
    let mut cancelled = 0;
    for limit in [1, 4, 8, 12, 16, 24, 32, 48, 64] {
        let calls = std::cell::Cell::new(0);
        let map = forest_edge();
        let result = map.landscape_point_with_cancel(TileCoord::new(91, 83), &|| {
            calls.set(calls.get() + 1);
            calls.get() == limit
        });
        if matches!(result, Err(crate::EnvironmentPageError::Cancelled)) {
            cancelled += 1;
            assert_eq!(
                map.landscape_point_with_cancel(at, &|| false).unwrap(),
                expected
            );
        } else {
            result.unwrap();
        }
    }
    assert!(cancelled > 1);
    assert_eq!(
        terrain.landscape_point_with_cancel(at, &|| false).unwrap(),
        expected
    );
}

#[test]
fn forest_trees_have_real_neighbors_across_the_ruggedness_boundary() {
    let map = forest_edge();
    let mut trees = std::collections::HashSet::new();
    for cy in 0..6 {
        for cx in 2..4 {
            let chunk = map.landscape_chunk_with_cancel(cx, cy, &|| false).unwrap();
            trees.extend(
                chunk
                    .resources
                    .iter()
                    .filter(|r| r.visual_family.is_tree())
                    .map(|r| r.node.tile),
            );
        }
    }
    let mut sides = [0; 2];
    for &at in &trees {
        if !(76..106).contains(&at.x) || !(1..191).contains(&at.y) {
            continue;
        }
        let h = map.sample_base_tile(at).geographic_height_centimeters;
        let rugged = map.lie(at, h, &|| false).unwrap().rugged;
        sides[usize::from(rugged >= 25)] += 1;
        assert!(
            trees.iter().any(|&other| apart(at, other) == 1),
            "isolated {at:?} at {rugged}"
        );
    }
    assert!(sides.iter().all(|&count| count > 0), "{sides:?}");
}
