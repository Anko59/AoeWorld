//! Versioned regions (#1524 W4 item 1): a kept answer lapses only when an
//! edit touches a chunk its witness read; an edit elsewhere leaves it.
use super::super::witness::Stamps;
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

/// A closed ring around (200, 20): its inside reaches nothing.
fn ring(grid: &mut Grid) {
    for d in -3..=3 {
        for (x, y) in [(200 + d, 17), (200 + d, 23), (197, 20 + d), (203, 20 + d)] {
            grid.set(TileCoord::new(x, y), RegionTile::Blocked);
        }
    }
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
fn an_unreachable_answer_reads_only_its_dry_side() {
    let mut grid = walled();
    ring(&mut grid);
    let mut regions = Regions::new(320, 64, LandBucket::Small);
    let (from, inside) = (TileCoord::new(5, 5), TileCoord::new(200, 20));
    assert!(!regions.reachable(&grid, 1, from, inside));
    let searched = regions.stats().searched;
    // The start's side of the map, far from the ring.
    regions.invalidate(TileCoord::new(60, 50), TileCoord::new(61, 51));
    assert!(!regions.reachable(&grid, 1, from, inside));
    assert_eq!(regions.stats().searched, searched);
    // Opening the ring changes the answer, and its chunk was read.
    grid.set(TileCoord::new(197, 20), RegionTile::Open);
    regions.invalidate(TileCoord::new(197, 20), TileCoord::new(198, 21));
    assert!(regions.reachable(&grid, 1, from, inside));
}

#[test]
fn a_route_refusal_is_kept_only_when_proved() {
    let mut grid = walled();
    ring(&mut grid);
    let mut regions = Regions::new(320, 64, LandBucket::Small);
    let (from, inside) = (TileCoord::new(5, 5), TileCoord::new(200, 20));
    let far = TileCoord::new(310, 60);
    // One node of allowance proves nothing: not kept as a refusal.
    regions.remember_failed_route(&grid, 1, from, far, 1);
    assert_eq!(regions.stats().refusals_kept, 0);
    regions.remember_failed_route(&grid, 1, from, inside, 64);
    assert_eq!(regions.stats().refusals_kept, 1);
    regions.invalidate(TileCoord::new(60, 50), TileCoord::new(61, 51));
    let beside = TileCoord::new(199, 20);
    assert!(regions.cached_route_refusal(&grid, 1, from, beside, 64));
    assert_eq!(regions.stats().refusal_hits, 1);
    regions.invalidate(TileCoord::new(199, 20), TileCoord::new(200, 21));
    assert!(!regions.cached_route_refusal(&grid, 1, from, beside, 64));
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

#[test]
fn a_straight_answer_through_a_gate_is_not_kept() {
    let mut grid = walled_base();
    let mut regions = Regions::new(120, 110, LandBucket::Small);
    let (outside, inside) = (TileCoord::new(50, 80), TileCoord::new(50, 45));
    // Another player's flood loads both endpoint chunks.
    assert!(!regions.reachable(&grid, 2, outside, inside));
    let kept = regions.stats().proofs_kept;
    assert!(regions.reachable(&grid, 1, outside, inside), "its own gate");
    assert_eq!(
        regions.stats().proofs_kept,
        kept,
        "the ray crosses the gate"
    );
    grid.locked_gates.insert(7);
    regions.gate_changed(7, &grid);
    assert!(!regions.reachable(&grid, 1, outside, inside), "locked");
}

#[test]
fn an_edit_voids_only_the_witnesses_that_read_its_chunk() {
    let mut stamps = Stamps::new(20, 20);
    let mut near = stamps.witness(vec![0, 1, 21]);
    let mut far = stamps.witness(vec![399]);
    let mut whole = stamps.whole();
    stamps.edit([21]);
    assert!(!stamps.current(&mut near));
    assert!(stamps.current(&mut far));
    assert!(!stamps.current(&mut whole));
    stamps.edit([398]);
    assert!(stamps.current(&mut far), "same super-chunk, other chunk");
    stamps.edit_all();
    assert!(!stamps.current(&mut far));
}

#[test]
fn a_large_witness_keeps_its_super_chunks() {
    let mut stamps = Stamps::new(64, 64);
    let mut wide = stamps.witness((0..2048).collect());
    stamps.edit([64 * 63 + 63]);
    assert!(stamps.current(&mut wide), "outside its super-chunks");
    stamps.edit([2047]);
    assert!(!stamps.current(&mut wide));
}

/// 199 realms on a map of 12,500 tiles used to hold 1.2 MB of stamps each.
#[test]
fn a_large_map_keeps_stamps_only_where_it_was_edited() {
    let (across, down) = (391, 391);
    let mut stamps = Stamps::new(across, down);
    assert_eq!(stamps.paged(), 0);
    let at = |x: i32, y: i32| (y * across + x) as u32;
    let mut beside = stamps.witness(vec![at(17, 8), at(390, 390)]);
    stamps.edit([at(16, 8), at(23, 15)]);
    assert_eq!(stamps.paged(), 1, "one corner of one super-chunk");
    assert!(stamps.current(&mut beside), "same super-chunk, other chunk");
    // The last chunk lies in a super-chunk that the map's edge cuts.
    stamps.edit([at(390, 390)]);
    assert_eq!(stamps.paged(), 2);
    assert!(!stamps.current(&mut beside));
    stamps.edit([at(390, 390) + 1]);
    assert_eq!(stamps.paged(), 2, "no such chunk");
}

/// Every chunk by itself, on a map whose edges cut super-chunks.
#[test]
fn each_chunk_answers_for_its_own_edits() {
    let count = 19 * 11;
    for edited in 0..count {
        let mut stamps = Stamps::new(19, 11);
        let mut kept: Vec<_> = (0..count).map(|c| stamps.witness(vec![c])).collect();
        stamps.edit([edited]);
        for (chunk, witness) in kept.iter_mut().enumerate() {
            assert_eq!(stamps.current(witness), chunk as u32 != edited);
        }
    }
}

#[test]
fn dilation_stays_on_the_map() {
    let stamps = Stamps::new(3, 2);
    let mut around = stamps.dilated([0]);
    around.sort_unstable();
    assert_eq!(around, vec![0, 1, 3, 4]);
}
