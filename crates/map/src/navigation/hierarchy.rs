//! Hierarchical route search over 32 x 32 chunks (HPA*). Entrances are pairs
//! of open tiles across a chunk border (one portal per open run); intra-chunk
//! costs and exact local land components are cached per chunk state.
//! Native match preparation installs immutable terrain, components and costs.
//! Only overlay changes rebuild local graphs under the planner budgets. A route
//! is planned over portals first; the caller refines each
//! hop locally with the exact tile planner. Spatial overlay fingerprints
//! update affected chunks after building, wall and depletion changes. Results
//! depend on inputs alone, never on cache state. The search is
//! bounded by an abstract-node cap and is deterministic: ties break on tile
//! coordinates.
use super::{DIAGONAL_COST, ORTHOGONAL_COST, heuristic};
use crate::{CHUNK_TILES, EnvironmentPageError, MapChunkGenerator, ResourceOverlay, WalkCell};
use aoe_core::TileCoord;
use std::cell::RefCell;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::sync::{Arc, OnceLock};
mod border;
mod decoded;
mod grid;
mod lands;
mod snapshot;
mod static_data;
mod water;
pub use snapshot::NavigationSnapshot;
mod packed;
pub use packed::NavigationStorage;
mod graph;
use graph::ChunkPortals;
pub use static_data::{NAVIGATION_FORMAT_VERSION, NavigationChunk, navigation_checksum};
mod prepared;
pub(crate) use prepared::{Resolution, ResolutionOutcome};

/// Upper bound for the retained portal lists and cost matrices of one
/// generator, the same budget as the walk cache.
pub(crate) const PORTAL_CACHE_MAX_BYTES: usize = 64 << 20;
/// Bounded nearest-destination memo entries per collision snapshot.
const MAX_CACHED_CHUNKS: usize = 262_144;
/// Default abstract-node expansion bound of one search.
pub const DEFAULT_HIERARCHY_EXPANSIONS: u32 = 8_192;
/// Weighted A*: the portal lattice makes an exact search fan out over a wide
/// band of chunks, and touching a chunk is the expensive part. A route found
/// this way costs at most this many times the optimum, which is enough to
/// guide local refinement and to prove connectivity.
const HEURISTIC_WEIGHT: u64 = 2;
type Key = (i32, i32);

mod cache;
pub(crate) use cache::PortalCache;
mod answers;
pub use answers::PortalAnswers;
pub(crate) use answers::{LegKey, Look, Shared, SharedLeg};

/// An entrance seen from one chunk: `tile` is inside it, `cross` is the open
/// tile on the other side of the border.
#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
struct Portal {
    tile: TileCoord,
    cross: TileCoord,
    crossing_cost: u32,
    bidirectional: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum HierarchicalOutcome {
    /// Portal tiles to walk through, in order (each pair is an entrance:
    /// the tile before the border, then the first tile after it), and the
    /// abstract cost of the whole route.
    Path {
        waypoints: Vec<TileCoord>,
        cost: u64,
    },
    /// Every reachable portal was exhausted: origin and goal are disconnected
    /// in the static terrain.
    Unreachable,
    /// The expansion bound ended the search first.
    Bounded,
    /// Origin or goal is not open ground.
    Invalid,
}

fn chunk_of(tile: TileCoord) -> Key {
    (
        tile.x.div_euclid(CHUNK_TILES),
        tile.y.div_euclid(CHUNK_TILES),
    )
}

fn inside(key: Key, tile: TileCoord) -> bool {
    chunk_of(tile) == key
}

/// (inside tile, outside tile) at offset `i` along border `side` (east, south,
/// west, north) of the chunk at `origin`.
fn border_pair(side: u8, origin: TileCoord, i: i32) -> (TileCoord, TileCoord) {
    let last = CHUNK_TILES - 1;
    match side {
        0 => (
            TileCoord::new(origin.x + last, origin.y + i),
            TileCoord::new(origin.x + last + 1, origin.y + i),
        ),
        1 => (
            TileCoord::new(origin.x + i, origin.y + last),
            TileCoord::new(origin.x + i, origin.y + last + 1),
        ),
        2 => (
            TileCoord::new(origin.x, origin.y + i),
            TileCoord::new(origin.x - 1, origin.y + i),
        ),
        _ => (
            TileCoord::new(origin.x + i, origin.y),
            TileCoord::new(origin.x + i, origin.y - 1),
        ),
    }
}

fn step_cost(from: TileCoord, to: TileCoord, mud: bool) -> u32 {
    terrain_cost(from.x != to.x && from.y != to.y, mud)
}

fn terrain_cost(diagonal: bool, mud: bool) -> u32 {
    let base = if diagonal {
        DIAGONAL_COST
    } else {
        ORTHOGONAL_COST
    };
    base * if mud { 3 } else { 2 } / 2
}

type Result<T> = std::result::Result<T, EnvironmentPageError>;

/// `(start, end)` index ranges (end exclusive) of one border's entrances: runs
/// of open pairs in which every neighbour is walkable to the next on both
/// sides (`linked[i]` joins pair `i - 1` to pair `i`). A height step or wall
/// inside a run of open pairs splits it, so each part keeps its own portal.
pub(super) fn entrance_runs(open: &[bool], linked: &[bool]) -> Vec<(i32, i32)> {
    let mut runs = Vec::new();
    let mut start: Option<usize> = None;
    for i in 0..=open.len() {
        let continues = i < open.len() && open[i] && (start.is_none() || linked[i]);
        if !continues && let Some(from) = start.take() {
            runs.push((from as i32, i as i32));
        }
        if i < open.len() && open[i] && start.is_none() {
            start = Some(i);
        }
    }
    runs
}

struct Ground<'a> {
    generator: &'a MapChunkGenerator,
    cancelled: &'a dyn Fn() -> bool,
    overlay: &'a ResourceOverlay,
    /// The chunks this view has looked up: a search reads a chunk at every
    /// expansion, and its collision fingerprint is a hash.
    portals: RefCell<crate::FastMap<Key, Arc<ChunkPortals>>>,
}

impl<'a> Ground<'a> {
    fn new(
        generator: &'a MapChunkGenerator,
        overlay: &'a ResourceOverlay,
        cancelled: &'a dyn Fn() -> bool,
    ) -> Self {
        Self {
            generator,
            cancelled,
            overlay,
            portals: RefCell::default(),
        }
    }
}

impl Ground<'_> {
    fn is_open(&self, tile: TileCoord) -> Result<bool> {
        Ok(self
            .generator
            .walk_at_with_cancel(tile, self.cancelled)?
            .is_some_and(|cell| {
                (cell.passable || self.overlay.bridge_connections(tile).is_some())
                    && !self.overlay.blocks_tile(tile)
                    && cell.node.is_none_or(|node| !self.overlay.blocks_node(node))
            }))
    }

    /// Dijkstra confined to one chunk from `source`; cost to every reached tile.
    fn local_costs(&self, key: Key, source: TileCoord) -> Result<BTreeMap<TileCoord, u32>> {
        let costs = grid::Grid::new(self, key)?.costs(source, self.cancelled)?;
        Ok(costs
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, cost)| *cost != u32::MAX)
            .map(|(at, cost)| (grid::tile(key, at), cost))
            .collect())
    }

    fn goal_costs(&self, key: Key, source: TileCoord) -> Result<BTreeMap<TileCoord, u32>> {
        let costs = grid::Grid::new(self, key)?.costs_to(source, self.cancelled)?;
        Ok(costs
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, cost)| *cost != u32::MAX)
            .map(|(at, cost)| (grid::tile(key, at), cost))
            .collect())
    }

    fn build_portals(&self, key: Key) -> Result<ChunkPortals> {
        Ok(self.build_portals_with_grid(key)?.0)
    }

    fn build_portals_with_grid(&self, key: Key) -> Result<(ChunkPortals, Option<grid::Grid>)> {
        let _span = self
            .generator
            .measure_navigation(crate::NavigationPhase::Portals);
        let origin = TileCoord::new(key.0 * CHUNK_TILES, key.1 * CHUNK_TILES);
        // Loaded navigation already contains all water/passability facts.
        // Dynamic rebuilds must never fall back to cold source residency.
        if !self.generator.has_static_navigation()
            && !self.overlay.bridge_in_chunk(key)
            && self.generator.open_water_certain_near(
                TileCoord::new(origin.x + CHUNK_TILES / 2, origin.y + CHUNK_TILES / 2),
                CHUNK_TILES / 2,
                self.cancelled,
            )?
        {
            let empty = ChunkPortals {
                portals: Vec::new(),
                costs: OnceLock::new(),
                labels: grid::Labels::Empty,
                components: 0,
                links: Vec::new(),
                packed: None,
                steps: OnceLock::new(),
            };
            return Ok((empty, None));
        }
        // The grid needs this projection in every case. Build it before border
        // probes so their inside cells reuse the same prepared walk chunk.
        let cells = self.generator.navigation_cells(key, self.cancelled)?;
        let grid = grid::Grid::from_cells(self, key, &cells)?;
        let portals = border::portals(self, key, &grid, &cells)?;
        let (labels, components, links) = grid.components();
        let chunk = ChunkPortals {
            costs: OnceLock::new(),
            portals,
            labels,
            components,
            links,
            packed: None,
            steps: OnceLock::new(),
        };
        Ok((chunk, Some(grid)))
    }

    fn portals(&self, key: Key) -> Result<Arc<ChunkPortals>> {
        if let Some(found) = self.portals.borrow().get(&key) {
            return Ok(Arc::clone(found));
        }
        let found = self.lookup_portals(key)?;
        self.portals.borrow_mut().insert(key, Arc::clone(&found));
        Ok(found)
    }

    fn lookup_portals(&self, key: Key) -> Result<Arc<ChunkPortals>> {
        let stamp = self.overlay.navigation_key(key);
        if stamp == [0; 32]
            && let Some(graph) = self.generator.static_navigation_graph(key)
        {
            return Ok(graph);
        }
        if let Ok(mut cache) = self.generator.portal_cache().lock()
            && let Some(found) = cache.chunk(key, stamp)
        {
            return Ok(found);
        }
        let (built, grid) = self.build_portals_with_grid(key)?;
        let built = Arc::new(built);
        if let Ok(mut cache) = self.generator.portal_cache().lock() {
            cache.insert(key, stamp, Arc::clone(&built));
            cache.grid = grid.map(|grid| (key, stamp, Box::new(grid)));
        }
        Ok(built)
    }

    /// The local land component of `tile`; `None` on closed ground.
    fn component(&self, tile: TileCoord) -> Result<Option<answers::Component>> {
        let key = chunk_of(tile);
        let label = self.portals(key)?.label(grid::index(tile));
        Ok((label != 0).then_some((key, label)))
    }

    fn ensure_costs(&self, key: Key, chunk: &ChunkPortals) -> Result<()> {
        if chunk.packed.is_some() {
            return Ok(());
        }
        if chunk.costs.get().is_none() {
            let _span = self
                .generator
                .measure_navigation(crate::NavigationPhase::PortalCosts);
            // The grid is a pure function of the chunk and its collision
            // fingerprint, so the one retained from its portal build is exact.
            let stamp = self.overlay.navigation_key(key);
            let retained = self
                .generator
                .portal_cache()
                .lock()
                .ok()
                .and_then(|mut cache| {
                    cache
                        .grid
                        .take_if(|(at, seen, _)| *at == key && *seen == stamp)
                        .map(|(_, _, grid)| grid)
                });
            let grid = match retained {
                Some(grid) => grid,
                None => Box::new(grid::Grid::new(
                    &Ground::new(self.generator, self.overlay, self.cancelled),
                    key,
                )?),
            };
            let mut costs = Vec::with_capacity(chunk.portals.len());
            for source in &chunk.portals {
                let reached = grid.costs(source.tile, self.cancelled)?;
                costs.push(
                    chunk
                        .portals
                        .iter()
                        .map(|portal| {
                            let cost = reached[grid::index(portal.tile)];
                            (cost != u32::MAX).then_some(cost)
                        })
                        .collect(),
                );
            }
            let _ = chunk.costs.set(costs);
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Node {
    Start,
    Portal(TileCoord),
    Goal,
}

/// Plans `origin` to `destination` over chunk portals.
pub fn hierarchical_route(
    generator: &MapChunkGenerator,
    origin: TileCoord,
    destination: TileCoord,
    max_expansions: u32,
) -> Result<HierarchicalOutcome> {
    hierarchical_route_with_overlay(
        generator,
        &ResourceOverlay::default(),
        origin,
        destination,
        max_expansions,
    )
}

/// Portal guidance over the current collision and bridge snapshot.
pub fn hierarchical_route_with_overlay(
    generator: &MapChunkGenerator,
    overlay: &ResourceOverlay,
    origin: TileCoord,
    destination: TileCoord,
    max_expansions: u32,
) -> Result<HierarchicalOutcome> {
    let mut search = incremental::Search::new(origin, destination, max_expansions);
    loop {
        if let Some(outcome) =
            search.poll_overlay(generator, overlay, &mut 65_536, None, &|| false)?
        {
            return Ok(outcome);
        }
    }
}

mod incremental;
pub(crate) use incremental::Search;

#[cfg(test)]
mod tests;
