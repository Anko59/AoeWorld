use super::*;

#[test]
fn frontier_preserves_total_cost_then_travel_cost_then_row_and_column() {
    let origin = TileCoord::new(2048, 4096);
    let base = 2_500_000_000;
    let mut heap = Frontier::new(origin, base);
    let mut ordered = vec![(base, 0, origin.y, origin.x)];
    for dx in [-1023, -1, 0, 1, 1023] {
        for dy in [-1023, -1, 0, 1, 1023] {
            for cost in [1024, 1448, 1023 * 1448] {
                for priority in [base - 1, base, base + 1, base + 3_000_000] {
                    let tile = TileCoord::new(origin.x + dx, origin.y + dy);
                    heap.push(tile, cost, priority);
                    ordered.push((priority, cost, tile.y, tile.x));
                }
            }
        }
    }
    ordered.sort_unstable();
    for (_, cost, y, x) in ordered {
        assert_eq!(heap.pop(), Some((cost, TileCoord::new(x, y))));
    }
    assert_eq!(heap.pop(), None);
}
