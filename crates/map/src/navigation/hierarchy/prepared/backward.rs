//! Meet the forward connectivity search from its proposed endpoint. If the
//! incoming component graph empties without meeting it, no member of that
//! graph can be reached from the origin. Exclude them and try the next
//! nearest candidate, keeping all settled forward work and chunk credits.
use super::*;

// The reverse tree can reject a small island cheaply. On a closed river
// separating two continents, the forward tree alone can certify the best
// reachable tile. Reserve most of the planner's allowance for that tree
// instead of paying to traverse both continents, then starting over.
// Count completed labels, never poll boundaries or physical cache hits.
const REVERSE_PROBES: usize = (crate::MAX_ROUTE_PLANNER_WORK / 16 / CHUNK_WORK) as usize;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Reverse {
    pub(super) rejected: BTreeSet<Component>,
    frontier: Frontier,
    /// The keys are exactly the components reached in reverse.
    pub(super) next: Tree,
    pub(super) join: Option<Component>,
    // Each scanned chunk contributes its best remaining tile. Rejection
    // only has to reopen the chunk whose candidate was removed.
    pub(super) candidates: BTreeSet<(i64, i32, i32)>,
    turn: bool,
}

impl Reverse {
    pub(super) fn len(&self) -> usize {
        // The planner charges one reached label and one successor per
        // entry, regardless of how the two are stored.
        2 * self.next.len() + self.frontier.len() + self.rejected.len() + self.candidates.len()
    }

    pub(super) fn update_hash(&self, hash: &mut blake3::Hasher) {
        hash.update(b"reverse-components");
        hash.update(&[u8::from(self.turn)]);
        hash.update(&(self.candidates.len() as u64).to_le_bytes());
        for &(distance, y, x) in &self.candidates {
            hash.update(&distance.to_le_bytes());
            hash.update(&y.to_le_bytes());
            hash.update(&x.to_le_bytes());
        }
        let label = |hash: &mut blake3::Hasher, ((x, y), label): Component| {
            hash.update(&x.to_le_bytes());
            hash.update(&y.to_le_bytes());
            hash.update(&label.to_le_bytes());
        };
        hash.update(&(self.next.len() as u64).to_le_bytes());
        let mut next: Vec<_> = self.next.iter().collect();
        next.sort_unstable_by_key(|&(component, _)| *component);
        for &(component, _) in &next {
            label(hash, *component);
        }
        hash.update(&(self.rejected.len() as u64).to_le_bytes());
        for &component in &self.rejected {
            label(hash, component);
        }
        hash.update(&(self.frontier.len() as u64).to_le_bytes());
        let parent = |hash: &mut blake3::Hasher, item: Option<Component>| {
            hash.update(&[u8::from(item.is_some())]);
            if let Some(component) = item {
                label(hash, component);
            }
        };
        parent(hash, self.join);
        hash.update(&(self.next.len() as u64).to_le_bytes());
        for (&key, &value) in next {
            parent(hash, Some(key));
            parent(hash, value);
        }
        for (distance, tile, next) in self.frontier.ordered() {
            parent(hash, next);
            hash.update(&distance.to_le_bytes());
            hash.update(&tile.x.to_le_bytes());
            hash.update(&tile.y.to_le_bytes());
        }
    }
}

impl Resolution {
    /// An actual forward tree, independent of tentative steps from
    /// the far side. A scout with no progress must yield to the scheduler.
    pub(crate) fn advance_front(&self) -> Option<TileCoord> {
        let tile = TileCoord::new(self.best.2, self.best.1);
        (chunk_of(tile) != chunk_of(self.origin) && self.best_component.is_some()).then_some(tile)
    }

    /// On a long AI march, a prefix is useful only if it cannot strand
    /// the order on a one-way drop or send it back to the same chunk.
    /// A shared guide can start anywhere in the first component and aim
    /// anywhere in the last one. For a fixed start, the squared distance
    /// saved is affine in the goal. Check the worst possible start at
    /// each goal corner to prove progress for every pair of actual tiles.
    pub(crate) fn staging_tile(
        &self,
        generator: &MapChunkGenerator,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<TileCoord>> {
        let Some(tile) = self.advance_front() else {
            return Ok(None);
        };
        let side = CHUNK_TILES as usize;
        let key = chunk_of(self.destination);
        for at in [0, side - 1, grid::CELLS - side, grid::CELLS - 1] {
            let goal = grid::tile(key, at);
            let start = closest_in_chunk(chunk_of(self.origin), goal);
            let after = squared_distance(tile, goal);
            // Require at least eight tiles of progress. The extra margin
            // also covers integer rounding in the square root.
            if squared_distance(start, goal) <= after + 16 * (after.isqrt() + 1) + 64 {
                return Ok(None);
            }
        }
        let ground = Ground::new(generator, self.atlas.overlay(), cancelled);
        let mut cursor = self.best_component;
        while let Some((to, other)) = cursor {
            if cancelled() {
                return Err(EnvironmentPageError::Cancelled);
            }
            cursor = self.parents.get(&(to, other)).copied().flatten();
            let Some((from, label)) = cursor else {
                return Ok((to == chunk_of(self.origin)).then_some(tile));
            };
            // Different labels inside one chunk are directed transitions.
            if from == to {
                return Ok(None);
            }
            let here = ground.component_graph(from)?;
            let there = ground.component_graph(to)?;
            let returns = here.portals().any(|p| {
                p.bidirectional
                    && chunk_of(p.cross) == to
                    && here.label(grid::index(p.tile)) == label
                    && there.label(grid::index(p.cross)) == other
            });
            if !returns {
                return Ok(None);
            }
        }
        Ok(None)
    }

    /// Every graph read by this proof, including branches that lost. An
    /// edit off the final path can still change a future choice of path.
    pub(crate) fn witnesses(&self) -> impl Iterator<Item = (Key, [u8; 32])> + '_ {
        self.chunks
            .iter()
            .map(|&key| (key, self.overlay().navigation_key(key)))
    }

    /// Convert the two component trees to the ordered entrances on a single
    /// connected walk. A same-chunk arc is a directed step between labels.
    pub(crate) fn entrances(
        &self,
        generator: &MapChunkGenerator,
        end: TileCoord,
        cancelled: &dyn Fn() -> bool,
        mut entered: impl FnMut(Component, usize),
    ) -> Result<Vec<TileCoord>> {
        let join = self.reverse.join.or(self.best_component);
        let mut path = Vec::new();
        let mut cursor = join;
        while let Some(at) = cursor {
            path.push(at);
            cursor = self.parents.get(&at).copied().flatten();
        }
        path.reverse();
        let mut next = self.reverse.join;
        while let Some(at) = next {
            next = self.reverse.next.get(&at).copied().flatten();
            if let Some(component) = next {
                path.push(component);
            }
        }
        let mut via = Vec::new();
        let ground = Ground::new(generator, self.atlas.overlay(), cancelled);
        for pair in path.windows(2) {
            if cancelled() {
                return Err(EnvironmentPageError::Cancelled);
            }
            let ((from, label), (to, other)) = (pair[0], pair[1]);
            let here = ground.component_graph(from)?;
            if from == to {
                let at = here
                    .first_tile(other)
                    .ok_or(EnvironmentPageError::Invalid)?;
                via.push(grid::tile(to, at));
                entered(pair[1], via.len());
                continue;
            }
            let there = ground.component_graph(to)?;
            let p = here
                .portals()
                .filter(|p| {
                    p.crossing_cost > 0
                        && chunk_of(p.cross) == to
                        && here.label(grid::index(p.tile)) == label
                        && there.label(grid::index(p.cross)) == other
                })
                .min_by_key(|p| (squared_distance(p.cross, end), p.tile, p.cross))
                .ok_or(EnvironmentPageError::Invalid)?;
            // The previous entrance can also be the departure tile.
            // Each crossing itself enters a different component.
            if via.last() != Some(&p.tile) {
                via.push(p.tile);
            }
            via.push(p.cross);
            entered(pair[1], via.len());
        }
        // The final walk within the destination component is per order.
        Ok(via)
    }

    pub(super) fn candidate_rank(&self) -> (i64, i32, i32) {
        self.reverse
            .candidates
            .first()
            .copied()
            .unwrap_or(self.best)
            .min(self.best)
    }

    pub(super) fn begin_candidate(&mut self) {
        let rank = self.candidate_rank();
        self.reverse.candidates.remove(&rank);
        self.candidate = TileCoord::new(rank.2, rank.1);
        self.phase = 2;
        let distance = squared_distance(self.origin, self.candidate);
        // Old entries may have different priorities after a rejection, but
        // still describe valid directed paths on the same captured ground.
        if self.parents.is_empty() {
            self.heap.start(distance, self.origin);
        }
        self.reverse.frontier.start(distance, self.candidate);
        self.reverse.turn = false;
    }

    pub(super) fn incoming_key(&self) -> Option<Key> {
        // Keep any reached labels as possible joins for the forward tree.
        // Pausing this frontier does not establish a disconnection.
        if self.reverse.turn
            && !self.heap.is_empty()
            && self.reverse.next.len() + self.reverse.rejected.len() < REVERSE_PROBES
        {
            self.reverse
                .frontier
                .first()
                .map(|(_, at, _)| chunk_of(*at))
        } else {
            None
        }
    }

    pub(super) fn walk_component(
        &mut self,
        ground: &Ground<'_>,
        settled: &mut Settled,
    ) -> Result<()> {
        if self.incoming_key().is_none() {
            self.reverse.turn = true;
            return self.component_step(ground, &mut settled.forward);
        }
        self.reverse.turn = false;
        if let Some((_, entry, next)) = self.reverse.frontier.pop_first() {
            self.incoming_step(ground, &mut settled.reverse, entry, next)?;
        }
        if self.reverse.frontier.is_empty() && self.outcome.is_none() {
            self.reverse
                .rejected
                .extend(self.reverse.next.drain().map(|(key, _)| key));
            let key = chunk_of(self.candidate);
            self.geometric
                .insert((squared_distance(self.candidate, self.destination), key));
            self.phase = 1;
        }
        Ok(())
    }

    fn incoming_step(
        &mut self,
        ground: &Ground<'_>,
        closed: &mut Closed,
        entry: TileCoord,
        next: Option<Component>,
    ) -> Result<()> {
        let key = chunk_of(entry);
        if !self.atlas.contains(key) {
            return Ok(());
        }
        if closed.contains(key) {
            debug_assert!(
                self.reverse.next.contains_key(&(key, 1))
                    || self.reverse.rejected.contains(&(key, 1))
            );
            return Ok(());
        }
        let chunk = ground.component_graph(key)?;
        let label = chunk.label(grid::index(entry));
        let component = (key, label);
        if label == 0 || self.reverse.rejected.contains(&component) {
            return Ok(());
        }
        let Entry::Vacant(slot) = self.reverse.next.entry(component) else {
            return Ok(());
        };
        slot.insert(next);
        closed.remember(key, chunk.components());
        if self.parents.contains_key(&component) {
            self.reverse.join = Some(component);
            self.outcome = Some(ResolutionOutcome::Destination(Some(self.candidate)));
            return Ok(());
        }
        let mut enqueue = self.reverse.frontier.expand(component, self.origin);
        for &tile in chunk.steps(key).incoming(label) {
            enqueue(tile);
        }
        Ok(())
    }
}
