use super::super::super::MapChunkGenerator;
use aoe_core::TileCoord;

#[test]
fn cancellation_and_outside_tiles_are_never_memoized_as_answers() {
    let generator = MapChunkGenerator::new([3; 32], 5, 64);
    let tile = TileCoord::new(10, 10);
    assert!(generator.tile_at_with_cancel(tile, &|| true).is_err());
    assert!(generator.tile_at(tile).is_some());
    assert!(generator.tile_at(TileCoord::new(-1, 0)).is_none());
    assert!(generator.tile_at(TileCoord::new(64, 0)).is_none());
}
