use super::*;
use std::cell::Cell;
const LIMIT: usize = 65_536;

#[test]
fn a_flood_reads_one_row_without_refreshing_or_reversing_a_known_step() {
    let mut steps = Steps::default();
    let at = TileCoord::new(0, 0);
    let next = [(0, -1), (-1, 0), (1, 0), (0, 1)].map(|(x, y)| TileCoord::new(x, y));
    assert_eq!(steps.get(at, [next[1]], |_| false), [false]);
    let reads = Cell::new(0);
    let open = steps.get(at, next, |_| {
        reads.set(reads.get() + 1);
        true
    });
    assert_eq!(open, [true, false, true, true]);
    assert_eq!((reads.get(), steps.rows.len(), steps.answers), (3, 1, 4));
    assert_eq!(steps.get(next[1], [at], |_| true), [true]);
    assert_eq!(steps.get(at, next, |_| false), open);
}

#[test]
fn a_row_can_straddle_the_last_remembered_step() {
    let mut steps = Steps::default();
    let directions = [(0, -1), (-1, 0), (1, 0), (0, 1)];
    for x in 0..(LIMIT as i32 / 4 - 1) {
        let next = directions.map(|(dx, dy)| TileCoord::new(x + dx, dy));
        steps.get(TileCoord::new(x, 0), next, |_| true);
    }
    let previous = TileCoord::new(100, 8);
    steps.get(previous, [TileCoord::new(101, 8)], |_| true);
    let from = TileCoord::new(100, 10);
    let next = directions.map(|(dx, dy)| TileCoord::new(100 + dx, 10 + dy));
    assert_eq!(steps.get(from, next, |_| false), [false; 4]);
    assert_eq!(steps.answers, LIMIT);
    let later = steps.get(from, next, |_| true);
    assert_eq!(later, [false, false, false, true]);
    assert_eq!(steps.get(from, next, |_| false), [false; 4]);
    assert_eq!(steps.rows.len(), LIMIT / 4 + 1);
}

#[test]
fn a_road_memo_allocates_entries_on_demand() {
    let memo = Memo::<usize>::default();
    assert_eq!(memo.0.borrow().values.capacity(), 0);
}

#[test]
fn memo_reuses_false_answers_and_bounds_memory_without_changing_misses() {
    let memo = Memo::default();
    for key in 0..LIMIT {
        assert!(!memo.get(key, || false));
    }
    assert_eq!(memo.0.borrow().values.len(), LIMIT);
    let reads = Cell::new(0);
    assert!(!memo.get(0, || {
        reads.set(reads.get() + 1);
        true
    }));
    assert_eq!(reads.get(), 0);
    for _ in 0..2 {
        assert!(memo.get(LIMIT, || {
            reads.set(reads.get() + 1);
            true
        }));
    }
    assert_eq!(reads.get(), 2);
    assert_eq!(memo.0.borrow().values.len(), LIMIT);
}
