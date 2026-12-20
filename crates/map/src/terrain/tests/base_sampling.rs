//! Base sampling without a bound environment fails closed.
use super::*;

#[test]
fn base_provider_without_environment_preserves_invalid_error() {
    let generator = MapChunkGenerator::new([23; 32], 17, 512);
    let tile = TileCoord::new(100, 100);
    assert_eq!(
        provider::sample_base_tile(&generator, tile, &|| false),
        Err(EnvironmentPageError::Invalid)
    );
}

/// #2413: a map with no elevation pages is gently rolling, so no walking zone ends at a cliff
/// of the relief itself: neighbouring tiles differ by at most the one level a walker climbs.
#[test]
fn fallback_relief_never_differs_by_more_than_one_level_between_neighbours() {
    for key in [[23; 32], [5; 32], [200; 32]] {
        let generator = MapChunkGenerator::new(key, 17, 512);
        let level = |x, y| {
            super::super::quantize_game_height(
                super::super::fallback::fallback_height(&generator, TileCoord::new(x, y)),
                super::super::compression_fallback(),
            )
        };
        for y in 0..96 {
            for x in 0..96 {
                for (nx, ny) in [(x + 1, y), (x, y + 1), (x + 1, y + 1)] {
                    assert!(
                        (i32::from(level(x, y)) - i32::from(level(nx, ny))).abs() <= 1,
                        "{x},{y} to {nx},{ny}"
                    );
                }
            }
        }
    }
}
