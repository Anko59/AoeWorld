use super::*;
use crate::game_world::terrain_fixtures::{build, trees};

#[test]
fn patch_crosses_diagonally_and_reenters_a_disconnected_piece_in_the_first_chunk() {
    let mut world = build("general-forest").world;
    let mut expected = vec![];
    for (x, y, w, h) in [
        (31, 129, 1, 1),
        (32, 130, 1, 4),
        (31, 134, 1, 1),
        (33, 130, 2, 2),
    ] {
        let rect = TileRect::from_xywh(x, y, w, h);
        trees(&mut world, rect);
        expected.extend(super::super::field::tiles(rect));
    }
    expected.sort_unstable();
    let mut blocks = PatchBlocks::new(&world).unwrap();
    let index = blocks.patch_at(TileCoord::new(31, 134), ResourceKind::Wood);
    assert_eq!(&*blocks.catalog.patches[index].data.tiles, expected);
    for tile in expected {
        assert_eq!(blocks.patch_at(tile, ResourceKind::Wood), index);
    }
}

#[test]
fn east_ray_includes_the_sixteenth_tile_across_a_seam_but_no_farther() {
    use super::super::holes;
    for x in [15, 30, 31, 32] {
        for gap in [1, 16, 17] {
            let mut chunks = holes::Chunks::new();
            for tile in super::super::field::tiles(TileRect::from_xywh(x, 31, gap + 2, 3)) {
                if tile.y != 32 || tile.x == x || tile.x == x + gap + 1 {
                    holes::insert(&mut chunks, tile);
                }
            }
            let mut claimed = vec![];
            holes::fill(
                &mut chunks,
                |_| true,
                |tiles| claimed.extend_from_slice(tiles),
            );
            assert_eq!(claimed.len(), if gap <= 16 { gap as usize } else { 0 });
        }
    }
}
