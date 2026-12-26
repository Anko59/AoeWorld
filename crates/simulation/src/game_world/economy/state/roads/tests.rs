use super::*;
use std::collections::{BTreeMap, BTreeSet};

type Components = BTreeMap<TileCoord, (TileCoord, TileCoord, Vec<TileCoord>)>;

/// Build from the whole set of road tiles, with no labels or area index.
fn rebuild(tiles: &BTreeSet<TileCoord>) -> Components {
    let mut left: BTreeSet<_> = tiles
        .iter()
        .map(|t| TileCoord::new(t.x.div_euclid(CELL), t.y.div_euclid(CELL)))
        .collect();
    let mut full = Components::new();
    while let Some(seed) = left.pop_first() {
        let mut stack = vec![seed];
        let mut cells = Vec::new();
        while let Some(at) = stack.pop() {
            cells.push(at);
            for y in at.y - 1..=at.y + 1 {
                for x in at.x - 1..=at.x + 1 {
                    let next = TileCoord::new(x, y);
                    if left.remove(&next) {
                        stack.push(next);
                    }
                }
            }
        }
        cells.sort_unstable();
        let low = TileCoord::new(
            cells.iter().map(|t| t.x).min().unwrap() * CELL,
            cells.iter().map(|t| t.y).min().unwrap() * CELL,
        );
        let high = TileCoord::new(
            (cells.iter().map(|t| t.x).max().unwrap() + 1) * CELL - 1,
            (cells.iter().map(|t| t.y).max().unwrap() + 1) * CELL - 1,
        );
        full.insert(seed, (low, high, cells));
    }
    full
}

fn check(roads: &Roads, tiles: &BTreeSet<TileCoord>) {
    let mut actual = Components::new();
    let mut count = 0;
    for (&key, net) in roads.networks() {
        let mut cells = net.cells.clone();
        cells.sort_unstable();
        assert!(cells.contains(&key));
        for at in &cells {
            assert_eq!(roads.cells[at].network, key);
        }
        count += cells.len();
        assert!(
            actual
                .insert(net.first, (net.min, net.max, cells))
                .is_none()
        );
    }
    assert_eq!(count, roads.cells.len());
    assert_eq!(actual, rebuild(tiles));
}

#[test]
fn joining_and_splitting_match_a_full_build_after_each_random_edit() {
    let mut roads = Roads::default();
    let mut tiles = BTreeSet::new();
    let mut state = 0x1568_b1e5_u32;
    let mut random = || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 16) as i32
    };
    for _ in 0..800 {
        // Two tiles per cell. Both sides of the area boundary, diagonals,
        // repeated link edits and a mix of large and small components.
        let x = random() % 18;
        let y = random() % 12;
        let tile = TileCoord::new(x * CELL + random() % 2, y * CELL);
        if tiles.insert(tile) {
            roads.insert(tile);
        } else {
            tiles.remove(&tile);
            roads.remove(&tile);
        }
        check(&roads, &tiles);
    }
    while let Some(tile) = tiles.pop_last() {
        roads.remove(&tile);
        check(&roads, &tiles);
    }
}
