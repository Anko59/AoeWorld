use super::super::super::MapChunkGenerator;
use aoe_core::TileCoord;

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn colliding_points_share_a_set_without_expanding_the_tables() {
    use super::{PointMemo, SLOTS};
    // These tiles collide in the point table. Alternating two nearby routes
    // must not force immutable terrain to be composed again on every read.
    let [a, b, c] = [0, 5599, 11198].map(|x| TileCoord::new(x, 0));
    let mut memo = PointMemo::default();
    for tile in [a, b] {
        memo.insert(tile, None);
        memo.insert_base(tile, None);
    }
    for tile in [a, b] {
        assert_eq!(memo.get(tile), Some(None));
        assert_eq!(memo.get_base(tile), Some(None));
    }
    assert_eq!(memo.slots.len(), SLOTS);
    assert_eq!(memo.bases.len(), SLOTS);
    memo.insert(c, None);
    memo.insert_base(c, None);
    assert_eq!(memo.get(a), None);
    assert_eq!(memo.get_base(a), None);
    for tile in [b, c] {
        assert_eq!(memo.get(tile), Some(None));
        assert_eq!(memo.get_base(tile), Some(None));
    }
}

#[test]
fn memoized_answers_equal_direct_evaluation_and_reset_with_inputs() {
    let generator = MapChunkGenerator::new([7; 32], 11, 256);
    for y in (0..256).step_by(7) {
        for x in (0..256).step_by(5) {
            let tile = TileCoord::new(x, y);
            let direct = generator
                .landscape_point_with_cancel(tile, &|| false)
                .expect("direct")
                .expect("inside");
            for _ in 0..2 {
                assert_eq!(generator.tile_at(tile), Some(direct.tile.terrain));
                assert_eq!(
                    generator.object_at(tile),
                    direct.resource.map(|resource| resource.node)
                );
            }
        }
    }
    let moved = generator.clone().with_latitude(466_000_000, 60_000);
    let tile = TileCoord::new(100, 100);
    assert_eq!(
        moved.tile_at(tile),
        moved
            .landscape_point_with_cancel(tile, &|| false)
            .expect("direct")
            .map(|point| point.tile.terrain)
    );
}

#[test]
fn cancellation_and_outside_tiles_are_never_memoized_as_answers() {
    let generator = MapChunkGenerator::new([3; 32], 5, 64);
    let tile = TileCoord::new(10, 10);
    assert!(generator.tile_at_with_cancel(tile, &|| true).is_err());
    assert!(generator.tile_at(tile).is_some());
    assert!(generator.tile_at(TileCoord::new(-1, 0)).is_none());
    assert!(generator.tile_at(TileCoord::new(64, 0)).is_none());
}

#[test]
fn base_table_returns_what_was_inserted_and_matches_edge_evaluation() {
    use super::{PointMemo, SLOTS};
    let generator = MapChunkGenerator::new([9; 32], 3, 128);
    let tile = TileCoord::new(20, 30);
    let base = generator
        .base_physical_tile_with_cancel(tile, &|| false)
        .expect("base");
    let mut memo = PointMemo::default();
    assert_eq!(memo.get_base(tile), None);
    memo.insert_base(tile, base);
    if SLOTS > 0 {
        assert_eq!(memo.get_base(tile), Some(base));
    } else {
        assert_eq!(memo.get_base(tile), None);
    }
    // A cold generator and a warmed one give identical edge answers.
    for y in 0..8 {
        for x in 0..8 {
            let from = TileCoord::new(x, y);
            for to in [TileCoord::new(x + 1, y), TileCoord::new(x + 1, y + 1)] {
                let first = generator.edge_between_with_cancel(from, to, &|| false);
                let again = generator.edge_between_with_cancel(from, to, &|| false);
                let fresh = MapChunkGenerator::new([9; 32], 3, 128).edge_between_with_cancel(
                    from,
                    to,
                    &|| false,
                );
                assert_eq!(first, again);
                assert_eq!(first, fresh);
            }
        }
    }
}

#[test]
fn memo_memory_is_a_fixed_budget() {
    use super::{Point, SLOTS};
    let bytes = SLOTS
        * (std::mem::size_of::<Option<(TileCoord, Point)>>()
            + std::mem::size_of::<Option<(TileCoord, Option<super::super::super::Tile>)>>()
            + 2 * std::mem::size_of::<Option<(TileCoord, bool)>>());
    assert!(bytes <= 40 << 20, "{bytes}");
    if cfg!(target_arch = "wasm32") {
        assert_eq!(SLOTS, 0);
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn rock_anchor_answers_are_bounded_and_distinguish_misses_from_empty_ground() {
    use super::{PointMemo, SLOTS};

    let [a, b, c] = [0, 5599, 11198].map(|x| TileCoord::new(x, 0));
    let mut memo = PointMemo::default();
    assert_eq!(memo.get_rock(a), None);
    memo.insert_rock(a, false);
    memo.insert_rock(b, true);
    assert_eq!(memo.get_rock(a), Some(false));
    assert_eq!(memo.get_rock(b), Some(true));
    memo.insert_rock(c, false);
    assert_eq!(memo.get_rock(a), None);
    assert_eq!(memo.get_rock(b), Some(true));
    assert_eq!(memo.get_rock(c), Some(false));
    assert_eq!(memo.rocks.len(), SLOTS);
}

#[test]
fn shallows_answers_are_kept_and_equal_a_fresh_generator() {
    let generator = MapChunkGenerator::new([5; 32], 17, 256);
    assert!(
        generator
            .shallows_at_with_cancel(TileCoord::new(3, 3), &|| true)
            .is_err()
    );
    for y in (0..256).step_by(3) {
        for x in (0..256).step_by(3) {
            let tile = TileCoord::new(x, y);
            let first = generator.shallows_at_with_cancel(tile, &|| false);
            let again = generator.shallows_at_with_cancel(tile, &|| false);
            let fresh =
                MapChunkGenerator::new([5; 32], 17, 256).shallows_at_with_cancel(tile, &|| false);
            assert_eq!(first, again);
            assert_eq!(first, fresh);
            if cfg!(not(target_arch = "wasm32")) {
                let kept = generator
                    .derived
                    .point
                    .lock()
                    .expect("memo")
                    .get_shallows(tile);
                assert_eq!(kept, first.ok());
            }
        }
    }
}
