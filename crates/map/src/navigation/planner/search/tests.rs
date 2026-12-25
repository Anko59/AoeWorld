use super::*;

#[path = "tests/record_storage.rs"]
mod record_storage;

#[test]
fn a_route_search_record_uses_one_word() {
    assert_eq!(size_of::<SearchRecord>(), size_of::<u64>());
}

#[test]
fn a_route_search_record_preserves_all_edges_and_the_largest_leg_cost() {
    let tile = TileCoord::new(21, 35);
    let maximum = u64::from(MAX_ROUTE_PLANNER_WORK) * u64::from(u32::MAX);
    assert_eq!(SearchRecord::new(0, (0, 0)).parent(tile), None);
    for direction in 0..8 {
        let (dx, dy) = neighbor_offset(direction);
        let record = SearchRecord::new(maximum, (dx, dy));
        assert_eq!(record.cost(), maximum);
        assert_eq!(
            record.parent(tile),
            Some(TileCoord::new(tile.x - dx, tile.y - dy))
        );
    }
}

#[test]
fn frontier_preserves_total_priority_order_and_logical_equality() {
    use super::super::frontier::Frontier;
    let nodes = (0..1000)
        .map(|n| OpenNode {
            total: n % 7,
            cost: n % 11,
            tile: TileCoord::new((n % 31) as i32, (n / 31) as i32),
        })
        .collect::<Vec<_>>();
    let mut forward = Frontier::default();
    let mut reverse = Frontier::default();
    let mut oracle = std::collections::BTreeSet::new();
    for &node in &nodes {
        forward.insert(node);
        oracle.insert(node);
    }
    for &node in nodes.iter().rev() {
        reverse.insert(node);
    }
    assert_eq!(forward, reverse);
    assert_eq!(
        forward.ordered().collect::<Vec<_>>(),
        oracle.iter().copied().collect::<Vec<_>>()
    );
    while let Some(expected) = oracle.pop_first() {
        assert_eq!(forward.pop_first(), Some(expected));
        assert_eq!(reverse.pop_first(), Some(expected));
        assert_eq!(forward.len(), oracle.len());
    }
    assert_eq!(forward.pop_first(), None);
}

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

/// One change to a search that its hash must see.
type Change<'a> = &'a dyn Fn(&mut SearchState);

#[test]
fn search_hash_sees_every_part_of_every_record_and_open_node() {
    let origin = TileCoord::new(0, 0);
    let destination = TileCoord::new(8, 8);
    let hash = |change: Change<'_>| {
        let mut planner = super::super::RoutePlanner::new(origin, destination, 1024);
        let mut search = SearchState::new(origin, destination);
        // The last ones are too far or too dear for a compact record.
        for (x, cost) in [(1, 5), (2, 9), (3, 9), (40_000, 7), (4, 1 << 40)] {
            let tile = TileCoord::new(x, 0);
            search.records.insert(tile, SearchRecord::new(cost, (1, 0)));
            search.open.insert(OpenNode::new(cost + 3, cost, tile));
        }
        change(&mut search);
        planner.search = Some(search);
        let mut hash = blake3::Hasher::new();
        planner.update_hash(&mut hash);
        *hash.finalize().as_bytes()
    };
    let record = |x, cost, edge| {
        move |search: &mut SearchState| {
            search
                .records
                .insert(TileCoord::new(x, 0), SearchRecord::new(cost, edge));
        }
    };
    let open = |total, cost, x| {
        move |search: &mut SearchState| {
            // One node leaves and another comes: the number stays the same.
            search.open.pop_first();
            search
                .open
                .insert(OpenNode::new(total, cost, TileCoord::new(x, 0)));
        }
    };
    let cases: [(&str, Change<'_>); 12] = [
        ("nothing", &|_| {}),
        ("a near cost", &record(1, 6, (1, 0))),
        ("a near parent", &record(1, 5, (0, 1))),
        ("a far cost", &record(40_000, 8, (1, 0))),
        ("a far parent", &record(40_000, 7, (0, 1))),
        ("a dear cost", &record(4, (1 << 40) + 1, (1, 0))),
        ("a new record", &record(5, 5, (1, 0))),
        ("two costs exchanged", &|search| {
            record(1, 9, (1, 0))(search);
            record(2, 5, (1, 0))(search);
        }),
        ("an open node", &open(8, 5, 6)),
        ("its total", &open(9, 5, 6)),
        ("its cost", &open(8, 6, 6)),
        ("its tile", &open(8, 5, 7)),
    ];
    let mut seen = std::collections::HashMap::new();
    for (name, change) in cases {
        if let Some(other) = seen.insert(hash(change), name) {
            panic!("{name} has the hash of {other}");
        }
    }
}

#[test]
fn revisiting_a_neighbor_does_not_duplicate_its_frontier_entry() {
    let origin = TileCoord::new(0, 0);
    let destination = TileCoord::new(1, 0);
    let mut search = SearchState::new(origin, destination);
    let expansion = ActiveExpansion {
        tile: origin,
        cost: 0,
        next_neighbor: 0,
    };
    for _ in 0..2 {
        ExpansionContext::new(destination, &Cliff, ResourceOverlay::empty(), &|| false)
            .expand_neighbor(&mut search, expansion, (1, 0))
            .unwrap();
        assert_eq!(search.open.len(), 2);
        assert_eq!(search.records.len(), 2);
    }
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

#[test]
fn provisional_progress_stays_inside_the_proof_collision_snapshot() {
    let current = ResourceOverlay::default();
    let mut snapshot = ResourceOverlay::default();
    snapshot
        .add_footprint(aoe_core::TileRect::from_xywh(1, 0, 1, 1))
        .unwrap();
    let from = TileCoord::new(0, 0);
    let to = TileCoord::new(1, 0);
    let mut search = SearchState::new(from, to);
    ExpansionContext::new(to, &Cliff, &current, &|| false)
        .with_proof_overlay(Some(&snapshot))
        .expand_neighbor(
            &mut search,
            ActiveExpansion {
                tile: from,
                cost: 0,
                next_neighbor: 0,
            },
            (1, 0),
        )
        .unwrap();
    assert!(!search.records.contains_key(&to));
}

/// The planner searches through its per-poll memo. A tile free in the live
/// overlay but blocked in the proof snapshot must stay out of the search:
/// the memo must not answer the snapshot's question with the live answer.
#[test]
fn memoized_search_still_reads_the_proof_snapshot() {
    let current = ResourceOverlay::default();
    let mut snapshot = ResourceOverlay::default();
    snapshot
        .add_footprint(aoe_core::TileRect::from_xywh(1, 0, 1, 1))
        .unwrap();
    let from = TileCoord::new(0, 0);
    let to = TileCoord::new(1, 0);
    let memo = super::super::memo::MemoTerrain::new(&Cliff, &current);
    let mut search = SearchState::new(from, to);
    ExpansionContext::new(to, &memo, &current, &|| false)
        .with_proof_overlay(Some(&snapshot))
        .expand_neighbor(
            &mut search,
            ActiveExpansion {
                tile: from,
                cost: 0,
                next_neighbor: 0,
            },
            (1, 0),
        )
        .unwrap();
    assert!(!search.records.contains_key(&to));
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

/// Cliff behind kept step masks, as the live game's step masks answer them;
/// counts the ground reads that still reach Cliff.
struct Masked(std::cell::Cell<u32>);
impl RouteTerrain for Masked {
    fn route_neighbor_known(
        &self,
        overlay: &ResourceOverlay,
        from: TileCoord,
        offset: (i32, i32),
    ) -> Option<bool> {
        neighbor_clear(&Cliff, overlay, from, offset, &|| false).ok()
    }
    fn route_walkable(
        &self,
        overlay: &ResourceOverlay,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        self.0.set(self.0.get() + 1);
        Cliff.route_walkable(overlay, tile, cancelled)
    }
    fn route_edge_clear(
        &self,
        from: TileCoord,
        to: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool, EnvironmentPageError> {
        self.0.set(self.0.get() + 1);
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
fn a_clear_kept_step_back_proves_the_reverse_step_without_reading_the_ground() {
    let overlay = ResourceOverlay::default();
    let tiles = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(x, y)| TileCoord::new(x, y));
    let mut unread = 0;
    for from in tiles {
        for to in tiles.into_iter().filter(|&to| to != from) {
            let offset = (to.x - from.x, to.y - from.y);
            let expand = |terrain: &dyn RouteTerrain| {
                let mut search = SearchState::new(from, to);
                ExpansionContext::new(to, terrain, &overlay, &|| false)
                    .with_proof_overlay(Some(&overlay))
                    .expand_neighbor(
                        &mut search,
                        ActiveExpansion {
                            tile: from,
                            cost: 0,
                            next_neighbor: 0,
                        },
                        offset,
                    )
                    .unwrap();
                search.records.contains_key(&to)
            };
            let masked = Masked(std::cell::Cell::new(0));
            assert_eq!(expand(&masked), expand(&Cliff), "{from:?} -> {to:?}");
            if masked.0.get() == 0 {
                unread += 1;
            }
        }
    }
    // Steps refused forward and two-way steps need the masks alone; only the
    // one-way diagonal up the cliff reads the ground, and is refused.
    assert_eq!(unread, 11);
}
