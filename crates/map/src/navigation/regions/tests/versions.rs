//! Versioned regions (#1524 W4 item 1): a kept answer lapses only when an
//! edit touches a chunk its witness read; an edit elsewhere leaves it.

use super::*;

/// 320 x 64 tiles (10 x 2 chunks), a wall at x = 40 with a gap at the
/// bottom, so no straight ray answers and a flood must run.
fn walled() -> Grid {
    let mut grid = Grid::new(320, 64);
    for y in 0..60 {
        grid.set(TileCoord::new(40, y), RegionTile::Blocked);
    }
    grid
}

#[test]
fn a_far_edit_keeps_a_proved_route_and_an_edit_on_its_path_drops_it() {
    let grid = walled();
    let mut regions = Regions::new(320, 64, LandBucket::Small);
    let (from, to) = (TileCoord::new(5, 5), TileCoord::new(100, 5));
    assert!(regions.reachable(&grid, 1, from, to));
    let searched = regions.stats().searched;
    regions.invalidate(TileCoord::new(300, 50), TileCoord::new(301, 51));
    assert!(regions.reachable(&grid, 1, from, to));
    assert_eq!(regions.stats().searched, searched, "kept across a far edit");
    assert_eq!(regions.stats().proof_stale, 0);
    regions.invalidate(TileCoord::new(10, 5), TileCoord::new(11, 6));
    assert!(regions.reachable(&grid, 1, from, to));
    assert!(regions.stats().searched > searched, "an edit on the path");
    assert_eq!(regions.stats().proof_stale, 1);
}

#[test]
fn a_gate_change_lapses_answers_that_read_the_gate_only() {
    let mut grid = walled_base();
    // A wall with a gap between two far tiles: a flood, not a ray, answers.
    for x in 96..119 {
        grid.set(TileCoord::new(x, 80), RegionTile::Blocked);
    }
    let mut regions = Regions::new(120, 110, LandBucket::Small);
    let (outside, inside) = (TileCoord::new(0, 0), TileCoord::new(45, 45));
    let (a, b) = (TileCoord::new(100, 100), TileCoord::new(100, 70));
    assert!(!regions.reachable(&grid, 2, outside, inside));
    assert!(regions.reachable(&grid, 2, a, b));
    assert!(regions.reachable(&grid, 2, a, b));
    let searched = regions.stats().searched;
    grid.open_gates.insert(7);
    regions.gate_changed(7, &grid);
    assert!(regions.reachable(&grid, 2, a, b));
    assert_eq!(regions.stats().searched, searched, "far from the gate");
    assert!(
        regions.reachable(&grid, 2, outside, inside),
        "read the gate"
    );
}
