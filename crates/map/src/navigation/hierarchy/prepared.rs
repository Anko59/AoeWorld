//! Lazy exact land connectivity over chunk-local components. Preparation
//! captures collision only; no terrain is composed until a query visits it.
use super::*;
use std::collections::BTreeSet;
use std::sync::Mutex;
mod resolution;
pub(crate) use resolution::{CHUNK_WORK, Resolution, ResolutionOutcome};

type Component = (Key, u16);
/// Parent lookup is on every step. Only hashing needs a canonical order.
type Tree = crate::FastMap<Component, Option<Component>>;
type Query = (Component, TileCoord);
/// Squared distance to a destination, then y and x: the order of endpoints.
pub(super) type Rank = (i64, i32, i32);

pub(super) fn squared_distance(tile: TileCoord, destination: TileCoord) -> i64 {
    let (dx, dy) = (
        i64::from(tile.x) - i64::from(destination.x),
        i64::from(tile.y) - i64::from(destination.y),
    );
    dx * dx + dy * dy
}

pub(super) fn closest_in_chunk(key: Key, destination: TileCoord) -> TileCoord {
    let low = grid::tile(key, 0);
    let high = grid::tile(key, grid::CELLS - 1);
    TileCoord::new(
        destination.x.clamp(low.x, high.x),
        destination.y.clamp(low.y, high.y),
    )
}

/// The eligible tile of a chunk nearest to `destination`, if it comes before
/// `best`. Squared distance increases strictly away from the clamped
/// destination along either axis. Search each side of a row only up to the
/// first eligible tile or the current best. Equal distances keep the y,x tie.
pub(super) fn nearest_in_chunk(
    key: Key,
    destination: TileCoord,
    before: Rank,
    allowed: impl Fn(TileCoord) -> bool,
) -> Option<Rank> {
    let closest = closest_in_chunk(key, destination);
    let rank = |tile: TileCoord| (squared_distance(tile, destination), tile.y, tile.x);
    if rank(closest) >= before {
        return None;
    }
    if allowed(closest) {
        return Some(rank(closest));
    }
    let mut best = before;
    let low = grid::tile(key, 0);
    let high = grid::tile(key, grid::CELLS - 1);
    for dy in [-1, 1] {
        let mut y = if dy < 0 { closest.y } else { closest.y + 1 };
        while (low.y..=high.y).contains(&y) {
            if rank(TileCoord::new(closest.x, y)) >= best {
                break;
            }
            for dx in [-1, 1] {
                let mut x = if dx < 0 { closest.x } else { closest.x + 1 };
                while (low.x..=high.x).contains(&x) {
                    let tile = TileCoord::new(x, y);
                    let next = rank(tile);
                    if next >= best {
                        break;
                    }
                    if allowed(tile) {
                        best = next;
                        break;
                    }
                    x += dx;
                }
            }
            y += dy;
        }
    }
    (best < before).then_some(best)
}

#[derive(Debug)]
pub(crate) struct Atlas {
    side: i32,
    overlay: ResourceOverlay,
    destinations: Mutex<BTreeMap<Query, TileCoord>>,
}

impl PartialEq for Atlas {
    fn eq(&self, other: &Self) -> bool {
        self.side == other.side && self.stamp() == other.stamp()
    }
}
impl Eq for Atlas {}

impl Atlas {
    pub(super) fn entry_count(&self) -> Option<usize> {
        self.destinations.lock().ok().map(|cache| cache.len())
    }

    fn contains(&self, key: Key) -> bool {
        key.0 >= 0 && key.1 >= 0 && key.0 < self.side && key.1 < self.side
    }
    pub(super) fn overlay(&self) -> &ResourceOverlay {
        &self.overlay
    }
    pub(super) fn stamp(&self) -> [u8; 32] {
        self.overlay.navigation_stamp()
    }

    pub(super) fn chunk(
        &self,
        generator: &MapChunkGenerator,
        key: Key,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Arc<ChunkPortals>> {
        // A pinned search always uses the captured collision snapshot, even
        // when a tree is depleted between polls. Never hold a cache lock while
        // composing terrain or constructing the local graph.
        let ground = Ground::new(generator, &self.overlay, cancelled);
        ground.portals(key)
    }

    fn remember(
        &self,
        parents: &Tree,
        mut at: Option<Component>,
        destination: TileCoord,
        endpoint: TileCoord,
    ) {
        if let Ok(mut cache) = self.destinations.lock() {
            while let Some(component) = at {
                cache.insert((component, destination), endpoint);
                at = parents.get(&component).copied().flatten();
            }
            while cache.len() > MAX_CACHED_CHUNKS {
                cache.pop_first();
            }
        }
    }

    fn nearest(
        self: &Arc<Self>,
        generator: &MapChunkGenerator,
        origin: TileCoord,
        destination: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<TileCoord>> {
        let key = chunk_of(origin);
        if !self.contains(key) {
            return Ok(None);
        }
        let chunk = self.chunk(generator, key, cancelled)?;
        let label = chunk.label(grid::index(origin));
        if label == 0 {
            return Ok(None);
        }
        if let Some(known) = self
            .destinations
            .lock()
            .ok()
            .and_then(|cache| cache.get(&((key, label), destination)).copied())
        {
            return Ok(Some(known));
        }
        let mut resolution = Resolution::new(Arc::clone(self), origin, destination);
        loop {
            match resolution.poll(generator, &mut 65_536, None, cancelled)? {
                Some(ResolutionOutcome::Destination(target)) => {
                    if let Some(tile) = target {
                        resolution.remember_endpoint(tile);
                    }
                    return Ok(target);
                }
                Some(ResolutionOutcome::Bounded) => return Err(EnvironmentPageError::Unavailable),
                None => {}
            }
        }
    }
}

impl MapChunkGenerator {
    #[cfg(test)]
    pub(super) fn prepared_navigation(&self, overlay: &ResourceOverlay) -> Option<Arc<Atlas>> {
        self.portal_cache()
            .lock()
            .ok()
            .and_then(|cache| cache.prepared.clone())
            .filter(|atlas| atlas.stamp() == overlay.navigation_stamp())
    }

    /// Capture collision for lazy navigation. Startup never composes terrain,
    /// floods chunks, or scans the map. Spatial fingerprints reuse unchanged
    /// local graphs on later snapshots; retained searches pin their old view.
    pub fn prepare_navigation(
        &self,
        overlay: &ResourceOverlay,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<()> {
        self.navigation_atlas(overlay, cancelled, true).map(drop)
    }

    pub(crate) fn refresh_navigation(
        &self,
        overlay: &ResourceOverlay,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<bool> {
        Ok(self.refresh_navigation_atlas(overlay, cancelled)?.is_some())
    }

    pub(super) fn refresh_navigation_atlas(
        &self,
        overlay: &ResourceOverlay,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Arc<Atlas>>> {
        self.navigation_atlas(overlay, cancelled, false)
    }

    /// Return the exact view under the same lock that publishes it. A search
    /// due to start after ground changed must keep its atlas whichever worker
    /// is first to refresh the shared slot.
    fn navigation_atlas(
        &self,
        overlay: &ResourceOverlay,
        cancelled: &dyn Fn() -> bool,
        initialize: bool,
    ) -> Result<Option<Arc<Atlas>>> {
        if cancelled() {
            return Err(EnvironmentPageError::Cancelled);
        }
        let mut cache = self
            .portal_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some(atlas) = &cache.prepared
            && atlas.stamp() == overlay.navigation_stamp()
        {
            return Ok(Some(Arc::clone(atlas)));
        }
        if cache.prepared.is_none() && !initialize {
            return Ok(None);
        }
        let side = self.navigation_chunk_side();
        if side <= 0 {
            return Err(EnvironmentPageError::Invalid);
        }
        let atlas = Arc::new(Atlas {
            side,
            overlay: overlay.navigation_snapshot(),
            destinations: Mutex::default(),
        });
        cache.prepared = Some(Arc::clone(&atlas));
        Ok(Some(atlas))
    }

    pub(crate) fn navigation_resolution(
        &self,
        overlay: &ResourceOverlay,
        origin: TileCoord,
        destination: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Resolution>> {
        Ok(self
            .refresh_navigation_atlas(overlay, cancelled)?
            .map(|atlas| Resolution::new(atlas, origin, destination)))
    }

    /// Exact nearest reachable tile (squared Euclidean distance, then y/x).
    /// Visits chunk components toward the destination, stopping as soon as
    /// connectivity is proved. Only a disconnected goal exhausts the reachable
    /// region. No inter-portal cost floods are needed for this query.
    pub fn navigation_destination(
        &self,
        overlay: &ResourceOverlay,
        origin: TileCoord,
        destination: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<TileCoord>> {
        self.refresh_navigation_atlas(overlay, cancelled)?
            .map_or(Ok(None), |atlas| {
                atlas.nearest(self, origin, destination, cancelled)
            })
    }
}

#[cfg(test)]
mod tests;
