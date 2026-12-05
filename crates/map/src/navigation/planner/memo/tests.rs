use super::*;
use std::cell::Cell;

struct Terrain(Cell<u32>);

impl RouteTerrain for Terrain {
    fn route_walkable(
        &self,
        _: &ResourceOverlay,
        _: TileCoord,
        _: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        Ok(true)
    }

    fn route_edge_clear(
        &self,
        _: TileCoord,
        _: TileCoord,
        _: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        Ok(true)
    }

    fn route_step_cost(
        &self,
        _: TileCoord,
        _: TileCoord,
        _: &dyn Fn() -> bool,
    ) -> Result<u32, EnvironmentPageError> {
        self.0.set(self.0.get() + 1);
        Ok(7)
    }
}

#[test]
fn a_route_poll_reserves_only_the_memo_tables_it_uses() {
    let terrain = Terrain(Cell::new(0));
    let memo = MemoTerrain::new(&terrain, ResourceOverlay::empty());
    assert_eq!(memo.costs.borrow().capacity(), 0);

    let from = TileCoord::new(0, 0);
    let to = TileCoord::new(1, 0);
    for _ in 0..2 {
        assert_eq!(memo.route_step_cost(from, to, &|| false).unwrap(), 7);
    }
    assert_eq!(terrain.0.get(), 1);
    assert!(memo.costs.borrow().capacity() >= MEMO_START);
    assert_eq!(memo.walkable.borrow().capacity(), 0);
    assert_eq!(memo.edges.borrow().capacity(), 0);
}
