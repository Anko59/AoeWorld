//! Demand-built chunk labels. Connectivity walks the shared region graph from
//! both ends: a small sealed goal is rejected without labelling its continent.
use super::flood::{Reach, squared};
use super::proofs::{Query, Reuse};
use super::{CHUNK, RegionGround, Regions, label};
use aoe_core::TileCoord;
use std::collections::{BTreeMap, BTreeSet};

pub(super) use super::flood::Node;

/// Border cells of one chunk in ascending cell order.
pub(super) fn border_cells() -> impl Iterator<Item = usize> {
    let side = CHUNK as usize;
    (0..side)
        .chain((1..side - 1).flat_map(move |y| [y * side, y * side + side - 1]))
        .chain((side - 1) * side..side * side)
}

impl Regions {
    pub(super) fn load(&mut self, ground: &dyn RegionGround, chunk: u32) {
        let invalidated = self.pending_dirty.remove(&chunk);
        if self.pending.contains_key(&chunk) && !invalidated {
            return;
        }
        if !self.chunks.is_empty() && !self.dirty.contains(&chunk) {
            self.pending
                .insert(chunk, self.chunks[chunk as usize].clone());
            self.forget_adjacency(chunk);
            return;
        }
        self.stats.builds = self.stats.builds.max(1);
        let input = label::input(ground, self.key(chunk), self.size);
        self.refresh_gate_access(ground, &input.classes);
        if let Some(previous) = self.pending.get(&chunk) {
            if previous.signature == input.signature {
                self.stats.unchanged += 1;
                return;
            }
            self.stats.relabels += 1;
        }
        let done = self.labelled(ground, chunk, input);
        self.pending.insert(chunk, done);
        self.forget_adjacency(chunk);
    }

    /// Drops the cached neighbours of `chunk`'s nodes and of its neighbours'.
    pub(super) fn forget_adjacency(&mut self, chunk: u32) {
        if self.adjacency.is_empty() {
            return;
        }
        let (cx, cy) = self.key(chunk);
        for y in cy - 1..=cy + 1 {
            for x in cx - 1..=cx + 1 {
                if x >= 0 && y >= 0 && x < self.chunks_x && y < self.chunks_y {
                    self.adjacency.remove(&((y * self.chunks_x + x) as u32));
                }
            }
        }
    }

    /// Labels every chunk under `min..=max` that is not labelled as its
    /// ground is now, so that no later search has to. Stops early when
    /// `cancelled` or when the ground cannot be read.
    pub fn load_area(
        &mut self,
        ground: &dyn RegionGround,
        (min, max): (TileCoord, TileCoord),
        cancelled: &dyn Fn() -> bool,
    ) {
        let within = |tile: i32, chunks: i32| tile.div_euclid(CHUNK).clamp(0, chunks - 1);
        for y in within(min.y, self.chunks_y)..=within(max.y, self.chunks_y) {
            for x in within(min.x, self.chunks_x)..=within(max.x, self.chunks_x) {
                if cancelled() || !ground.available() {
                    return;
                }
                self.load(ground, (y * self.chunks_x + x) as u32);
            }
        }
    }

    /// Chunks whose labels are held.
    pub fn loaded_chunks(&self) -> usize {
        self.pending.len()
    }

    /// The chunk and connected ground of `tile`: its tiles share every
    /// `reachable` answer of one player.
    pub fn local_ground(
        &mut self,
        ground: &dyn RegionGround,
        tile: TileCoord,
    ) -> Option<(u32, u16)> {
        self.lazy_node(ground, tile)
    }

    pub(super) fn lazy_node(&mut self, ground: &dyn RegionGround, tile: TileCoord) -> Option<Node> {
        let chunk = self.chunk_of(tile)?;
        self.load(ground, chunk);
        let label = self.pending[&chunk].labels.at(label::index(tile));
        (label != 0).then_some((chunk, label))
    }

    pub(super) fn allowed_node(&self, player: u32, node: Node, start: Node) -> bool {
        let gate = self.pending[&node.0].gates[usize::from(node.1) - 1];
        let initial = self.pending[&start.0].gates[usize::from(start.1) - 1];
        if self.locked(gate) {
            return false;
        }
        node == start || (gate.is_some() && gate == initial) || self.admits(player, gate)
    }

    pub(super) fn adjacent(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        node: Node,
        start: Node,
        reverse: bool,
    ) -> BTreeSet<Node> {
        let (chunk, own) = node;
        let cached = self.adjacency.get(&chunk).and_then(|nodes| {
            nodes
                .adjacent
                .iter()
                .find(|(label, back, _)| *label == own && *back == reverse)
                .map(|(_, _, next)| next.clone())
        });
        if let Some(next) = cached {
            return next
                .into_iter()
                .filter(|&next| self.allowed_node(player, next, start))
                .collect();
        }
        let mut out = BTreeSet::new();
        for &(a, b, both) in &self.pending[&chunk].local {
            if (a == own && !reverse) || (b == own && reverse) {
                out.insert((chunk, if reverse { a } else { b }));
            }
            if both && ((b == own && !reverse) || (a == own && reverse)) {
                out.insert((chunk, if reverse { b } else { a }));
            }
        }
        let at = label::origin(self.key(chunk));
        // Only border cells can step into another chunk. Visit them in
        // ascending cell order, as a full scan would, and collect crossings
        // before loading so each neighbouring chunk is loaded once, in order
        // of first use. Loading never changes this chunk's labels or steps.
        let mut crossings = Vec::new();
        let mut others: Vec<u32> = Vec::with_capacity(8);
        let current = &self.pending[&chunk];
        for cell in border_cells() {
            if current.labels.at(cell) != own {
                continue;
            }
            let (x, y) = (cell as i32 % CHUNK, cell as i32 / CHUNK);
            for (direction, (dx, dy)) in label::NEIGHBOURS.into_iter().enumerate() {
                // A step that stays inside the chunk's own cells never
                // reaches another chunk (nor leaves the map).
                if (0..CHUNK).contains(&(x + dx)) && (0..CHUNK).contains(&(y + dy)) {
                    continue;
                }
                let next = TileCoord::new(at.x + x + dx, at.y + y + dy);
                let Some(other) = self.chunk_of(next).filter(|&other| other != chunk) else {
                    continue;
                };
                // A forward edge is already captured in this chunk's halo.
                // Reverse edges must read the neighbouring chunk's step mask.
                if !reverse && !current.steps.at(cell).allows(direction, self.bucket) {
                    continue;
                }
                let slot = others
                    .iter()
                    .position(|&seen| seen == other)
                    .unwrap_or_else(|| {
                        others.push(other);
                        others.len() - 1
                    });
                crossings.push((direction, next, slot));
            }
        }
        for &other in &others {
            self.load(ground, other);
        }
        let neighbours: Vec<_> = others.iter().map(|other| &self.pending[other]).collect();
        for (direction, next, slot) in crossings {
            let (other, neighbour) = (others[slot], neighbours[slot]);
            if reverse
                && !neighbour
                    .steps
                    .at(label::index(next))
                    .allows(7 - direction, self.bucket)
            {
                continue;
            }
            let label = neighbour.labels.at(label::index(next));
            if label != 0 {
                out.insert((other, label));
            }
        }
        self.adjacency.entry(chunk).or_default().adjacent.push((
            own,
            reverse,
            out.iter().copied().collect(),
        ));
        out.retain(|&next| self.allowed_node(player, next, start));
        out
    }

    pub(super) fn lazy_reachable_bounded(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
        limit: u32,
    ) -> Option<bool> {
        if limit == 0 {
            return None;
        }
        let Some(start) = self.lazy_node(ground, from) else {
            return Some(false);
        };
        let Some(goal) = self.lazy_node(ground, to) else {
            return Some(false);
        };
        let query = Query(player, start, goal);
        // Kept for these two regions by other tiles. A deck in one of them is
        // an open question to the lands, whatever is kept.
        if self.proofs.get_steps(query) == Some((false, u32::MAX))
            && ![from, to].iter().any(|&tile| ground.on_deck(tile))
        {
            return Some(false);
        }
        // Most ways are short, so the lands are asked only when none was found.
        self.proved(ground, query, Reuse::Within(limit), |regions| {
            regions.connected_bounded(ground, player, start, goal, Some(limit), None)
        })
        .or_else(|| {
            self.on_other_land(ground, query, [from, to])
                .then_some(false)
        })
    }

    pub(super) fn lazy_reachable(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
    ) -> bool {
        if !ground.available() {
            return false;
        }
        let known = self.current_query(player, from, to);
        if let Some(answer) = known.and_then(|query| self.known_reach(query)) {
            return answer;
        }
        // Keep the cheap witness for endpoints whose chunks are still cold.
        if self.clear_ray(ground, player, from, to) {
            if let Some(query) = known
                && let Some(chunks) = self.ray_chunks(ground, from, to)
            {
                let witness = self.proofs.stamps.witness(chunks);
                self.proofs.insert(query, true, u32::MAX, witness);
            }
            return true;
        }
        let Some(start) = self.lazy_node(ground, from) else {
            return false;
        };
        let Some(goal) = self.lazy_node(ground, to) else {
            return false;
        };
        let query = Query(player, start, goal);
        if self.on_other_land(ground, query, [from, to]) {
            return false;
        }
        self.proved(ground, query, Reuse::Any, |regions| {
            regions.connected_bounded(ground, player, start, goal, None, None)
        })
        .unwrap_or(false)
    }

    /// Whether the two ends lie on lands nothing joins. A flood would read a
    /// whole land to say this (#2434). The answer is kept with `u32::MAX`
    /// steps, and no list of chunks bears it out: any edit may be the bridge.
    pub(super) fn on_other_land(
        &mut self,
        ground: &dyn RegionGround,
        query: Query,
        [from, to]: [TileCoord; 2],
    ) -> bool {
        let apart = query.1 != query.2 && ground.apart(from, to);
        if apart {
            let witness = self.proofs.stamps.whole();
            self.proofs.insert(query, false, u32::MAX, witness);
        }
        apart
    }

    pub(super) fn lazy_frontier(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        target: TileCoord,
    ) -> Option<TileCoord> {
        let start = self.lazy_node(ground, from)?;
        if let Some(all) = self.proofs.reach(player, start) {
            if self
                .lazy_node(ground, target)
                .is_some_and(|goal| all.contains(&goal))
            {
                return Some(target);
            }
            return self.frontier_within(&all, from, target);
        }
        let mut reach = Reach::default();
        if let Some(goal) = self.lazy_node(ground, target)
            && self.connected_learning(ground, player, (start, goal), &mut reach)
        {
            return Some(target);
        }
        let clamped = TileCoord::new(
            target.x.clamp(0, self.size.0 - 1),
            target.y.clamp(0, self.size.1 - 1),
        );
        let first = self.chunk_of(clamped)?;
        let mut queue = BTreeSet::from([(self.chunk_distance(first, target), first)]);
        let mut seen = BTreeSet::from([first]);
        let mut best: Option<(i64, i64, i32, i32)> = None;
        while ground.available() {
            // Once the start's whole reach is known, the answer lies in its
            // own chunks: no chunk of the unreachable side is read (#978).
            if let Some(all) = reach.all.take().map(std::sync::Arc::new) {
                self.proofs.keep_reach(player, start, all.clone());
                return self.frontier_within(&all, from, target);
            }
            let Some((distance, chunk)) = queue.pop_first() else {
                break;
            };
            if best.is_some_and(|(d, ..)| distance > d) {
                break;
            }
            self.load(ground, chunk);
            // Only labels not already known unreachable can hold the answer:
            // a chunk of an unreachable continent costs a look at its
            // labels, not a sort of its every cell (#978).
            let gates = &self.pending[&chunk].gates;
            let open: Vec<bool> = std::iter::once(false)
                .chain((1..=gates.len() as u16).map(|label| {
                    gates[usize::from(label) - 1].is_none()
                        && reach.answer((chunk, label)) != Some(false)
                }))
                .collect();
            if !open.contains(&true) {
                self.queue_neighbours(chunk, target, &mut queue, &mut seen);
                continue;
            }
            let at = label::origin(self.key(chunk));
            let mut candidates = Vec::new();
            self.stats.frontier_cells += super::CELLS as u64;
            for cell in 0..super::CELLS {
                let tile = TileCoord::new(at.x + cell as i32 % CHUNK, at.y + cell as i32 / CHUNK);
                let label = self.pending[&chunk].labels.at(cell);
                if !open[usize::from(label)] {
                    continue;
                }
                let key = (squared(tile, target), squared(tile, from), tile.y, tile.x);
                if best.is_none_or(|b| key < b) {
                    candidates.push((key, (chunk, label)));
                }
            }
            candidates.sort_unstable();
            for (key, node) in candidates {
                if self.connected_learning(ground, player, (start, node), &mut reach) {
                    best = Some(key);
                    break;
                }
            }
            self.queue_neighbours(chunk, target, &mut queue, &mut seen);
        }
        best.map(|(_, _, y, x)| TileCoord::new(x, y))
    }

    /// Queues `chunk`'s unseen neighbours by their distance to `target`.
    fn queue_neighbours(
        &self,
        chunk: u32,
        target: TileCoord,
        queue: &mut BTreeSet<(i64, u32)>,
        seen: &mut BTreeSet<u32>,
    ) {
        let (cx, cy) = self.key(chunk);
        for (dx, dy) in label::NEIGHBOURS {
            let (x, y) = (cx + dx, cy + dy);
            if x < 0 || y < 0 || x >= self.chunks_x || y >= self.chunks_y {
                continue;
            }
            let next = (y * self.chunks_x + x) as u32;
            if seen.insert(next) {
                queue.insert((self.chunk_distance(next, target), next));
            }
        }
    }

    /// `lazy_frontier`'s answer from `all`, the start's whole reach: the
    /// best non-gate tile of its nodes, their chunks visited nearest the
    /// target first with the same tie-break.
    fn frontier_within(
        &self,
        all: &BTreeSet<Node>,
        from: TileCoord,
        target: TileCoord,
    ) -> Option<TileCoord> {
        let mut chunks = BTreeMap::<u32, Vec<u16>>::new();
        for &(chunk, label) in all {
            chunks.entry(chunk).or_default().push(label);
        }
        let mut order: Vec<_> = chunks
            .into_iter()
            .map(|(chunk, labels)| (self.chunk_distance(chunk, target), chunk, labels))
            .collect();
        order.sort_unstable_by_key(|&(distance, chunk, _)| (distance, chunk));
        let mut best: Option<(i64, i64, i32, i32)> = None;
        for (distance, chunk, labels) in order {
            if best.is_some_and(|(d, ..)| distance > d) {
                break;
            }
            let pending = &self.pending[&chunk];
            let at = label::origin(self.key(chunk));
            for cell in 0..super::CELLS {
                let label = pending.labels.at(cell);
                if label == 0
                    || pending.gates[usize::from(label) - 1].is_some()
                    || !labels.contains(&label)
                {
                    continue;
                }
                let tile = TileCoord::new(at.x + cell as i32 % CHUNK, at.y + cell as i32 / CHUNK);
                let key = (squared(tile, target), squared(tile, from), tile.y, tile.x);
                if best.is_none_or(|b| key < b) {
                    best = Some(key);
                }
            }
        }
        best.map(|(_, _, y, x)| TileCoord::new(x, y))
    }
}
