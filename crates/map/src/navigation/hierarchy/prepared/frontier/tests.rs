use super::*;

#[test]
fn portal_frontier_deduplicates_per_parent_and_preserves_canonical_ties() {
    let goal = TileCoord::new(47, 47);
    let mut heap = Frontier::default();
    let mut expected = std::collections::BTreeSet::new();
    for label in [2, 1] {
        let parent = ((1, 1), label);
        let mut push = heap.expand(parent, goal);
        for y in 31..=64 {
            for x in 31..=64 {
                let tile = TileCoord::new(x, y);
                push(tile);
                push(tile);
                expected.insert((
                    super::super::squared_distance(tile, goal),
                    tile,
                    Some(parent),
                ));
            }
        }
    }
    let ordered = heap.ordered();
    assert_eq!(ordered, expected.into_iter().collect::<Vec<_>>());
    let mut rebuilt = Frontier::default();
    for &entry in ordered.iter().rev() {
        rebuilt.0.push(Reverse(entry));
    }
    assert_eq!(heap, rebuilt);
    for entry in ordered {
        assert_eq!(heap.first(), Some(&entry));
        assert_eq!(heap.pop_first(), Some(entry));
    }
    assert!(heap.is_empty());
}
