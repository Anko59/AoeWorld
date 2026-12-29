use super::*;

#[test]
fn search_hash_ignores_record_and_frontier_insertion_history() {
    let hash = |reverse| {
        let origin = TileCoord::new(0, 0);
        let destination = TileCoord::new(8, 8);
        let mut planner = super::super::RoutePlanner::new(origin, destination, 1024);
        let mut search = SearchState::new(origin, destination);
        let mut indices = (1..=32).collect::<Vec<_>>();
        if reverse {
            indices.reverse();
        }
        for n in indices {
            let tile = TileCoord::new(1 + n % 8, n / 8);
            search
                .records
                .insert(tile, SearchRecord::new(n as u64, (1, 0)));
            search.open.insert(OpenNode {
                total: (n % 3) as u64,
                cost: n as u64,
                tile,
            });
        }
        planner.search = Some(search);
        let mut hash = blake3::Hasher::new();
        planner.update_hash(&mut hash);
        hash.finalize()
    };
    assert_eq!(hash(false), hash(true));
}

struct SharedGround;
impl RouteTerrain for SharedGround {
    fn memoize_route_queries(&self) -> bool {
        false
    }
    fn route_walkable(
        &self,
        overlay: &ResourceOverlay,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        Cliff.route_walkable(overlay, tile, cancelled)
    }
    fn route_edge_clear(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        Cliff.route_edge_clear(from, to, cancelled)
    }
    fn route_step_cost(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<u32, EnvironmentPageError> {
        Cliff.route_step_cost(from, to, cancelled)
    }
}

#[test]
fn adapters_with_shared_ground_keep_the_same_incremental_paths_and_work() {
    let run = |terrain: &dyn RouteTerrain| {
        let mut planner =
            super::super::RoutePlanner::new(TileCoord::new(0, 0), TileCoord::new(1, 1), 1024);
        let mut polls = Vec::new();
        for _ in 0..128 {
            let result = planner.poll(terrain, ResourceOverlay::empty(), 1, &|| false);
            let done = matches!(result, crate::RoutePlannerPoll::Complete);
            polls.push((result, planner.work()));
            if done {
                break;
            }
        }
        assert!(
            polls
                .iter()
                .any(|(p, _)| matches!(p, crate::RoutePlannerPoll::Path(_)))
        );
        polls
    };
    assert_eq!(run(&Cliff), run(&SharedGround));
}

struct Cliff;
impl RouteTerrain for Cliff {
    fn route_walkable(
        &self,
        overlay: &ResourceOverlay,
        tile: TileCoord,
        _: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        Ok((0..2).contains(&tile.x) && (0..2).contains(&tile.y) && !overlay.blocks_tile(tile))
    }
    fn route_edge_clear(
        &self,
        from: TileCoord,
        to: TileCoord,
        _: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        let height = |tile: TileCoord| match (tile.x, tile.y) {
            (0, 0) => 1_i32,
            (1, 1) => 2,
            _ => 0,
        };
        Ok((height(from) - height(to)).abs() <= 1)
    }
    fn route_step_cost(
        &self,
        _: TileCoord,
        _: TileCoord,
        _: &dyn Fn() -> bool,
    ) -> Result<u32, EnvironmentPageError> {
        Ok(1_024)
    }
}

#[test]
fn provisional_progress_cannot_take_a_one_way_cliff_step() {
    let overlay = ResourceOverlay::default();
    let from = TileCoord::new(0, 0);
    let to = TileCoord::new(1, 1);
    for (proof, allowed) in [(None, true), (Some(&overlay), false)] {
        let mut search = SearchState::new(from, to);
        ExpansionContext::new(to, &Cliff, &overlay, &|| false)
            .with_proof_overlay(proof)
            .expand_neighbor(
                &mut search,
                ActiveExpansion {
                    tile: from,
                    cost: 0,
                    next_neighbor: 0,
                },
                (1, 1),
            )
            .unwrap();
        assert_eq!(search.records.contains_key(&to), allowed);
    }
}

/// Counts every terrain read; a dominated neighbour must need none.
struct Counting(std::cell::Cell<u32>);
impl RouteTerrain for Counting {
    fn route_walkable(
        &self,
        _: &ResourceOverlay,
        _: TileCoord,
        _: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        self.0.set(self.0.get() + 1);
        Ok(true)
    }
    fn route_edge_clear(
        &self,
        _: TileCoord,
        _: TileCoord,
        _: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        self.0.set(self.0.get() + 1);
        Ok(true)
    }
    fn route_step_cost(
        &self,
        _: TileCoord,
        _: TileCoord,
        _: &dyn Fn() -> bool,
    ) -> Result<u32, EnvironmentPageError> {
        self.0.set(self.0.get() + 1);
        Ok(0)
    }
}

#[test]
fn a_dominated_neighbour_skips_terrain_but_still_observes_cancellation() {
    let overlay = ResourceOverlay::default();
    let (origin, active) = (TileCoord::new(0, 0), TileCoord::new(1, 0));
    let expansion = ActiveExpansion {
        tile: active,
        cost: 0,
        next_neighbor: 0,
    };
    let terrain = Counting(std::cell::Cell::new(0));
    let mut search = SearchState::new(origin, TileCoord::new(5, 0));
    let before = search.clone();
    ExpansionContext::new(TileCoord::new(5, 0), &terrain, &overlay, &|| false)
        .expand_neighbor(&mut search, expansion, (-1, 0))
        .unwrap();
    assert_eq!(terrain.0.get(), 0, "an equal-cost record cannot improve");
    assert_eq!(search, before);
    let cancelled = ExpansionContext::new(TileCoord::new(5, 0), &terrain, &overlay, &|| true)
        .expand_neighbor(&mut search, expansion, (-1, 0));
    assert!(matches!(
        cancelled,
        Err(Terminal::Environment(EnvironmentPageError::Cancelled))
    ));
    // A zero-cost step to a costlier record still reads and improves it.
    search.records.insert(origin, SearchRecord::new(1, (-1, 0)));
    ExpansionContext::new(TileCoord::new(5, 0), &terrain, &overlay, &|| false)
        .expand_neighbor(&mut search, expansion, (-1, 0))
        .unwrap();
    assert!(terrain.0.get() > 0);
    assert_eq!(
        search.records.get(&origin).expect("origin record").cost(),
        0
    );
}
