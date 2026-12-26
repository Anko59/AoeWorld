//! Budgeted exact component refinement. Cached answers never change its work
//! or traversal: replay progress depends on the captured collision alone.
use super::*;
#[path = "backward.rs"]
mod backward;
#[path = "frontier/mod.rs"]
mod frontier;
use frontier::{Closed, Frontier, Settled};
use std::collections::hash_map::Entry;

pub(crate) const CHUNK_WORK: u32 = grid::CELLS as u32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum ResolutionOutcome {
    Destination(Option<TileCoord>),
    Bounded,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Resolution {
    atlas: Arc<Atlas>,
    origin: TileCoord,
    destination: TileCoord,
    candidate: TileCoord,
    phase: u8,
    credit: u32,
    stage_work: u32,
    work: u64,
    chunks: BTreeSet<Key>,
    /// `chunks` as a bit per atlas chunk: the poll loop asks it once per step.
    visited: Vec<u64>,
    geometric: BTreeSet<(i64, Key)>,
    geometric_seen: BTreeSet<Key>,
    heap: Frontier,
    parents: Tree,
    best: Rank,
    best_component: Option<Component>,
    reverse: Box<backward::Reverse>,
    outcome: Option<ResolutionOutcome>,
    /// A completed reverse flood proved these tiles cannot be reached from
    /// the origin. Excluding them from endpoint selection avoids flooding a
    /// whole continent merely to reject a small sealed destination pocket.
    excluded: BTreeSet<TileCoord>,
}

impl Resolution {
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn replay_progress(&self) -> (u8, u32, u32, u64, usize) {
        (
            self.phase,
            self.credit,
            self.stage_work,
            self.work,
            self.chunks.len(),
        )
    }

    pub(crate) fn overlay(&self) -> &ResourceOverlay {
        self.atlas.overlay()
    }

    /// With every atlas tile eligible, a different endpoint certifies that
    /// even the atlas without player-specific gates cannot reach the goal.
    pub(crate) fn disconnection(&self, endpoint: TileCoord) -> Option<(TileCoord, [u8; 32])> {
        (endpoint != self.destination && self.excluded.is_empty())
            .then(|| (self.origin, self.atlas.stamp()))
    }

    pub(crate) fn new(atlas: Arc<Atlas>, origin: TileCoord, destination: TileCoord) -> Self {
        let key = chunk_of(destination);
        let key = (
            key.0.clamp(0, atlas.side - 1),
            key.1.clamp(0, atlas.side - 1),
        );
        let visited = vec![0; (atlas.side as usize).pow(2).div_ceil(64)];
        Self {
            atlas,
            origin,
            destination,
            candidate: destination,
            phase: 0,
            credit: 0,
            stage_work: 0,
            work: 0,
            visited,
            chunks: BTreeSet::new(),
            geometric: BTreeSet::from([(
                squared_distance(closest_in_chunk(key, destination), destination),
                key,
            )]),
            geometric_seen: BTreeSet::from([key]),
            heap: Frontier::default(),
            parents: Tree::default(),
            best: (squared_distance(origin, destination), origin.y, origin.x),
            best_component: None,
            reverse: Box::default(),
            outcome: None,
            excluded: BTreeSet::new(),
        }
    }

    pub(crate) fn inherit_chunks(&mut self, chunks: BTreeSet<Key>) {
        self.visited.fill(0);
        for &key in &chunks {
            if let Some((word, bit)) = self.chunk_bit(key) {
                self.visited[word] |= bit;
            }
        }
        self.chunks = chunks;
    }

    fn chunk_bit(&self, key: Key) -> Option<(usize, u64)> {
        let side = i64::from(self.atlas.side);
        let (x, y) = (i64::from(key.0), i64::from(key.1));
        let at = y * side + x;
        ((0..side).contains(&x) && (0..side).contains(&y))
            .then_some((at as usize / 64, 1 << (at % 64)))
    }

    fn has_chunk(&self, key: Key) -> bool {
        match self.chunk_bit(key) {
            Some((word, bit)) => self.visited[word] & bit != 0,
            None => self.chunks.contains(&key),
        }
    }

    fn add_chunk(&mut self, key: Key) {
        if let Some((word, bit)) = self.chunk_bit(key) {
            self.visited[word] |= bit;
        }
        self.chunks.insert(key);
    }

    pub(crate) fn exclude_sealed(&mut self, tiles: BTreeSet<TileCoord>) {
        self.excluded = tiles;
    }

    pub(crate) fn into_search(
        self,
        origin: TileCoord,
        destination: TileCoord,
        maximum: u32,
    ) -> super::super::incremental::Search {
        super::super::incremental::Search::with_preparation(
            origin,
            destination,
            maximum,
            self.atlas,
            self.chunks,
        )
    }

    fn next_key(&self) -> Option<Key> {
        match self.phase {
            0 => Some(chunk_of(self.origin)),
            1 => self
                .geometric
                .first()
                .filter(|entry| entry.0 <= self.candidate_rank().0)
                .map(|entry| entry.1),
            _ => self
                .incoming_key()
                .or_else(|| self.heap.first().map(|entry| chunk_of(entry.1))),
        }
        .filter(|key| self.atlas.contains(*key))
    }

    pub(crate) fn preparation_tile(&self) -> Option<TileCoord> {
        self.next_key().map(|key| grid::tile(key, 0))
    }

    pub(crate) fn retained_entries(&self) -> usize {
        self.chunks.len()
            + self.geometric.len()
            + self.geometric_seen.len()
            + self.heap.len()
            + self.parents.len()
            + self.reverse.len()
            + self.excluded.len()
    }

    pub(crate) fn touches(&self, area: aoe_core::TileRect) -> bool {
        self.chunks
            .iter()
            .copied()
            .chain(self.next_key())
            .any(|key| {
                let low = grid::tile(key, 0);
                low.x < area.max.x
                    && low.y < area.max.y
                    && low.x + CHUNK_TILES > area.min.x
                    && low.y + CHUNK_TILES > area.min.y
            })
    }

    pub(crate) fn poll(
        &mut self,
        generator: &MapChunkGenerator,
        remaining: &mut u32,
        limits: Option<(u32, usize)>,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<ResolutionOutcome>> {
        let _span = generator.measure_navigation(crate::NavigationPhase::Components);
        // Keep graph shortcuts local to the pinned collision view, without
        // increasing the memory held by a pending route between ticks.
        let mut settled = Settled::default();
        let atlas = Arc::clone(&self.atlas);
        let ground = Ground::new(generator, atlas.overlay(), cancelled);
        loop {
            if cancelled() {
                return Err(EnvironmentPageError::Cancelled);
            }
            if let Some(outcome) = self.outcome {
                return Ok(Some(outcome));
            }
            if limits.is_some_and(|(work, entries)| {
                (self.work >= u64::from(work)
                    && !(self.stage_work > 0 && self.credit == self.stage_work))
                    || self.retained_entries() > entries
            }) {
                self.outcome = Some(ResolutionOutcome::Bounded);
                continue;
            }
            if *remaining == 0 {
                return Ok(None);
            }
            let next = self.next_key();
            if self.credit == 0 {
                let chunk = next.is_some_and(|key| !self.has_chunk(key));
                self.stage_work = if chunk { CHUNK_WORK } else { 1 };
            }
            let allowed = limits.map_or(u32::MAX, |(maximum, _)| {
                u64::from(maximum)
                    .saturating_sub(self.work)
                    .min(u64::from(u32::MAX)) as u32
            });
            let take = (*remaining).min(self.stage_work - self.credit).min(allowed);
            self.credit += take;
            self.work += u64::from(take);
            *remaining -= take;
            if self.credit < self.stage_work {
                return Ok(None);
            }
            self.credit = 0;
            if self.stage_work == CHUNK_WORK
                && let Some(key) = next
            {
                self.add_chunk(key);
            }
            self.step(&ground, &mut settled)?;
        }
    }

    fn step(&mut self, ground: &Ground<'_>, settled: &mut Settled) -> Result<()> {
        if self.phase == 0 {
            let key = chunk_of(self.origin);
            if !self.atlas.contains(key) {
                self.outcome = Some(ResolutionOutcome::Destination(None));
                return Ok(());
            }
            let chunk = ground.component_graph(key)?;
            let label = chunk.label(grid::index(self.origin));
            if label == 0 {
                self.outcome = Some(ResolutionOutcome::Destination(None));
            } else {
                self.best_component = Some((key, label));
                self.phase = 1;
            }
            return Ok(());
        }
        if self.phase == 1 {
            return self.geometric_step(ground);
        }
        self.walk_component(ground, settled)
    }

    fn geometric_step(&mut self, ground: &Ground<'_>) -> Result<()> {
        let Some((_, key)) = self
            .geometric
            .first()
            .copied()
            .filter(|entry| entry.0 <= self.candidate_rank().0)
        else {
            self.begin_candidate();
            return Ok(());
        };
        self.geometric.pop_first();
        let chunk = ground.component_graph(key)?;
        // A component unreachable from every boundary entry and the origin
        // cannot be entered. Reject these certified local islands before
        // choosing an endpoint, including when the requested tile is blocked.
        // Keep incoming-only portals and follow directed local links; never
        // assume a one-way drop can be traversed backwards.
        let origin = if inside(key, self.origin) {
            chunk.label(grid::index(self.origin))
        } else {
            0
        };
        let mut entered = chunk.entered(key, origin);
        for &(_, label) in self.reverse.rejected.range((key, 0)..=(key, u16::MAX)) {
            entered.to_mut()[usize::from(label)] = false;
        }
        let reached = self.best;
        if self.improve_endpoint(key, &chunk, |label| entered[usize::from(label)]) {
            self.reverse.candidates.insert(self.best);
            self.best = reached;
        }
        for (dx, dy) in [(0, -1), (-1, 0), (1, 0), (0, 1)] {
            let next = (key.0 + dx, key.1 + dy);
            if self.atlas.contains(next) && self.geometric_seen.insert(next) {
                self.geometric.insert((
                    squared_distance(closest_in_chunk(next, self.destination), self.destination),
                    next,
                ));
            }
        }
        Ok(())
    }

    /// Only direct destination lookups consult this cache. Corridor and
    /// incremental searches already keep their own results and never read
    /// it. Avoid writing a second copy of every path under the atlas lock.
    pub(super) fn remember_endpoint(&self, result: TileCoord) {
        self.atlas.remember(
            &self.parents,
            self.reverse.join.or(self.best_component),
            self.destination,
            result,
        );
    }

    fn component_step(&mut self, ground: &Ground<'_>, closed: &mut Closed) -> Result<()> {
        let Some((_, entry, parent)) = self.heap.pop_first() else {
            let result = TileCoord::new(self.best.2, self.best.1);
            self.outcome = Some(ResolutionOutcome::Destination(Some(result)));
            return Ok(());
        };
        let key = chunk_of(entry);
        if !self.atlas.contains(key) {
            return Ok(());
        }
        if closed.contains(key) {
            debug_assert!(self.parents.contains_key(&(key, 1)));
            return Ok(());
        }
        let chunk = ground.component_graph(key)?;
        let label = chunk.label(grid::index(entry));
        debug_assert!(label <= chunk.components());
        let component = (key, label);
        if label == 0 {
            return Ok(());
        }
        let Entry::Vacant(slot) = self.parents.entry(component) else {
            return Ok(());
        };
        slot.insert(parent);
        closed.remember(key, chunk.components());
        if self.reverse.next.contains_key(&component)
            || (inside(key, self.candidate) && chunk.label(grid::index(self.candidate)) == label)
        {
            self.reverse.join = Some(component);
            self.outcome = Some(ResolutionOutcome::Destination(Some(self.candidate)));
            return Ok(());
        }
        if self.improve_endpoint(key, &chunk, |local| local == label) {
            self.best_component = Some(component);
        }
        let mut enqueue = self.heap.expand(component, self.candidate);
        for &tile in chunk.steps(key).outgoing(label) {
            enqueue(tile);
        }
        Ok(())
    }

    fn improve_endpoint(
        &mut self,
        key: Key,
        chunk: &graph::ComponentGraph<'_>,
        eligible: impl Fn(u16) -> bool,
    ) -> bool {
        let nearer = nearest_in_chunk(key, self.destination, self.best, |tile| {
            eligible(chunk.label(grid::index(tile))) && !self.excluded.contains(&tile)
        });
        self.best = nearer.unwrap_or(self.best);
        nearer.is_some()
    }

    pub(crate) fn update_hash(&self, hash: &mut blake3::Hasher) {
        // Inherited chunk credit is authoritative progress, unlike the
        // generator's physical caches. Hash its canonical frontier as well.
        hash.update(b"lazy-components");
        self.reverse.update_hash(hash);
        hash.update(&(self.excluded.len() as u64).to_le_bytes());
        for tile in &self.excluded {
            hash.update(&tile.x.to_le_bytes());
            hash.update(&tile.y.to_le_bytes());
        }
        hash.update(&self.atlas.stamp());
        for tile in [self.origin, self.destination, self.candidate] {
            hash.update(&tile.x.to_le_bytes());
            hash.update(&tile.y.to_le_bytes());
        }
        hash.update(&[self.phase]);
        hash.update(&self.credit.to_le_bytes());
        hash.update(&self.stage_work.to_le_bytes());
        hash.update(&self.work.to_le_bytes());
        for keys in [&self.chunks, &self.geometric_seen] {
            hash.update(&(keys.len() as u64).to_le_bytes());
            for key in keys {
                hash.update(&key.0.to_le_bytes());
                hash.update(&key.1.to_le_bytes());
            }
        }
        hash.update(&(self.geometric.len() as u64).to_le_bytes());
        for (distance, key) in &self.geometric {
            hash.update(&distance.to_le_bytes());
            hash.update(&key.0.to_le_bytes());
            hash.update(&key.1.to_le_bytes());
        }
        hash.update(&(self.heap.len() as u64).to_le_bytes());
        for (distance, tile, parent) in self.heap.ordered() {
            hash.update(&distance.to_le_bytes());
            hash.update(&tile.x.to_le_bytes());
            hash.update(&tile.y.to_le_bytes());
            hash_component(hash, parent);
        }
        hash.update(&(self.parents.len() as u64).to_le_bytes());
        let mut parents: Vec<_> = self.parents.iter().collect();
        parents.sort_unstable_by_key(|&(component, _)| *component);
        for (component, parent) in parents {
            hash_component(hash, Some(*component));
            hash_component(hash, *parent);
        }
        hash.update(&self.best.0.to_le_bytes());
        hash.update(&self.best.1.to_le_bytes());
        hash.update(&self.best.2.to_le_bytes());
        hash_component(hash, self.best_component);
        match self.outcome {
            None => {
                hash.update(&[0]);
            }
            Some(ResolutionOutcome::Bounded) => {
                hash.update(&[1]);
            }
            Some(ResolutionOutcome::Destination(None)) => {
                hash.update(&[2]);
            }
            Some(ResolutionOutcome::Destination(Some(tile))) => {
                hash.update(&[3]);
                hash.update(&tile.x.to_le_bytes());
                hash.update(&tile.y.to_le_bytes());
            }
        }
    }
}

fn hash_component(hash: &mut blake3::Hasher, component: Option<Component>) {
    hash.update(&[u8::from(component.is_some())]);
    if let Some((key, label)) = component {
        hash.update(&key.0.to_le_bytes());
        hash.update(&key.1.to_le_bytes());
        hash.update(&label.to_le_bytes());
    }
}
