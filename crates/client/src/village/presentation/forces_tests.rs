use super::*;
use wasm_bindgen_test::wasm_bindgen_test;

/// One row for every owner in every block of a report widened to `side` cells.
fn report(side: u16, owners: u32) -> Vec<(u16, PlayerId, UnitKind, u32)> {
    let middles = || (0..256 / side).map(move |block| block * side + side / 2);
    middles()
        .flat_map(|y| middles().map(move |x| y * 256 + x))
        .flat_map(|cell| (0..owners).map(move |id| (cell, PlayerId(id), UnitKind::Knight, 1)))
        .collect()
}

#[wasm_bindgen_test]
fn a_widened_report_is_read_in_blocks_of_its_own_width() {
    let size = [4096, 4096];
    for (side, owners) in [(1, 1), (2, 2), (4, 5), (8, 20)] {
        let blocks = Blocks::of(&report(side, owners), size);
        assert_eq!(blocks.side, side);
    }
    // Four cells of 16 tiles: the block at 64 ends at 128.
    let blocks = Blocks::of(&report(4, 5), size);
    assert_eq!(blocks.at([64, 127]), [4, 4]);
    let region = |x, width| TileRect::from_xywh(x, 0, width, 512);
    assert!(blocks.inside([4, 4], region(64, 64)));
    assert!(!blocks.inside([4, 4], region(65, 512)));
    assert!(!blocks.inside([4, 4], region(0, 127)));
    // A short report was never widened, wherever its rows lie.
    assert_eq!(Blocks::of(&report(256, 1), size).side, 1);
}
