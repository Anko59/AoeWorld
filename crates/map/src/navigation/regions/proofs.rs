//! Exact directed answers shared by walkers and contacts on the same regions.
use super::{CHUNK, RegionGround, RegionReachability, Regions, label, sparse::ReachableChunks};
use aoe_core::TileCoord;
use std::collections::{BTreeSet, HashMap};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

pub(super) type Node = (u32, u16);
const SLOTS: usize = 2048;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct Query(pub(super) u32, pub(super) Node, pub(super) Node);

impl Query {
    fn slot(self) -> usize {
        let mut hash = DefaultHasher::new();
        self.hash(&mut hash);
        hash.finish() as usize % SLOTS
    }
}

#[derive(Clone, Copy, Debug)]
struct Proof {
    query: Query,
    generation: u64,
    reachable: bool,
    /// Flood steps the answer took (`u32::MAX`: not a flood's): a bounded
    /// lookup may reuse it only within its own allowance.
    steps: u32,
}

#[derive(Clone, Copy, Debug)]
struct RouteRefusal {
    query: Query,
    generation: u64,
    disconnected: bool,
}

#[derive(Debug)]
struct SparseProof {
    key: (u32, Node),
    chunks: Arc<ReachableChunks>,
    frontier: Option<(TileCoord, TileCoord)>,
}

/// Which kept verdict a flood may take instead of running.
#[derive(Clone, Copy)]
pub(super) enum Reuse {
    /// Any: only the verdict is wanted.
    Any,
    /// One the flood finished within this many steps: a bounded lookup's
    /// verdict never depends on what is warm.
    Within(u32),
    /// Only "reachable": a frontier walk learns its start's reach from a flood
    /// that ran dry, so an unreachable verdict must still be walked.
    Reachable,
}

#[derive(Debug, Default)]
pub(super) struct Proofs {
    generation: u64,
    slots: Box<[Option<Proof>]>,
    /// Disconnections checked after an actual route refusal. Separate slots
    /// keep successful movement queries from evicting route refusals.
    refusals: Box<[Option<RouteRefusal>]>,
    /// A start's whole reach per player, as a frontier walk learned it: the
    /// next walk from it reads its own chunks only (#1179). Cleared with the
    /// proofs, so a ground edit cannot leave a stale reach.
    reaches: HashMap<(u32, Node), Arc<BTreeSet<Node>>>,
    sparse: Vec<SparseProof>,
}

impl Proofs {
    pub(super) fn invalidate(&mut self) {
        // An edit anywhere on the connecting path (or between failed
        // frontiers) can change its answer. Leave old slots to be replaced.
        self.generation += 1;
        self.reaches.clear();
        self.sparse.clear();
    }

    pub(super) fn sparse_reach(&self, player: u32, start: Node) -> Option<Arc<ReachableChunks>> {
        self.sparse
            .iter()
            .find(|proof| proof.key == (player, start))
            .map(|proof| proof.chunks.clone())
    }

    pub(super) fn keep_sparse_reach(
        &mut self,
        player: u32,
        start: Node,
        reached: Arc<ReachableChunks>,
    ) {
        const SLOTS: usize = 8;
        if self.sparse.len() == SLOTS {
            self.sparse.remove(0);
        }
        self.sparse.push(SparseProof {
            key: (player, start),
            chunks: reached,
            frontier: None,
        });
    }

    pub(super) fn sparse_frontier(
        &self,
        player: u32,
        start: Node,
        goal: TileCoord,
    ) -> Option<TileCoord> {
        let (target, frontier) = self
            .sparse
            .iter()
            .find(|proof| proof.key == (player, start))?
            .frontier?;
        (target == goal).then_some(frontier)
    }

    pub(super) fn keep_sparse_frontier(
        &mut self,
        player: u32,
        start: Node,
        goal: TileCoord,
        frontier: TileCoord,
    ) {
        if let Some(proof) = self
            .sparse
            .iter_mut()
            .find(|proof| proof.key == (player, start))
        {
            proof.frontier = Some((goal, frontier));
        }
    }

    pub(super) fn reach(&self, player: u32, start: Node) -> Option<Arc<BTreeSet<Node>>> {
        self.reaches.get(&(player, start)).cloned()
    }

    pub(super) fn keep_reach(&mut self, player: u32, start: Node, all: Arc<BTreeSet<Node>>) {
        self.reaches.insert((player, start), all);
    }

    pub(super) fn get(&self, query: Query) -> Option<bool> {
        self.get_steps(query).map(|(reachable, _)| reachable)
    }

    fn get_steps(&self, query: Query) -> Option<(bool, u32)> {
        let proof = self.slots.get(query.slot())?.as_ref()?;
        (proof.generation == self.generation && proof.query == query)
            .then_some((proof.reachable, proof.steps))
    }

    fn refusal(&self, query: Query) -> Option<bool> {
        let entry = self.refusals.get(query.slot())?.as_ref()?;
        (entry.generation == self.generation && entry.query == query).then_some(entry.disconnected)
    }

    fn keep_refusal(&mut self, query: Query, refused: bool) {
        if self.refusals.is_empty() {
            self.refusals = vec![None; SLOTS].into_boxed_slice();
        }
        self.refusals[query.slot()] = Some(RouteRefusal {
            query,
            generation: self.generation,
            disconnected: refused,
        });
    }

    pub(super) fn insert(&mut self, query: Query, reachable: bool, steps: u32) {
        if self.slots.is_empty() {
            self.slots = vec![None; SLOTS].into_boxed_slice();
        }
        self.slots[query.slot()] = Some(Proof {
            query,
            generation: self.generation,
            reachable,
            steps,
        });
    }
}

impl Regions {
    fn current_lazy_node(&self, tile: TileCoord) -> Option<Node> {
        let chunk = self.chunk_of(tile)?;
        if self.pending_dirty.contains(&chunk) {
            return None;
        }
        let label = self.pending.get(&chunk)?.labels.at(label::index(tile));
        (label != 0).then_some((chunk, label))
    }

    pub(super) fn current_query(
        &self,
        player: u32,
        from: TileCoord,
        to: TileCoord,
    ) -> Option<Query> {
        Some(Query(
            player,
            self.current_lazy_node(from)?,
            self.current_lazy_node(to)?,
        ))
    }

    /// `flood`'s verdict on `query`, read from and kept in the proofs of
    /// today's ground (#978: 68% of Eurasia's steady floods repeated one
    /// since the last ground edit). A finished flood is exact; `reuse` says
    /// which kept verdict may stand for this flood without changing anything
    /// else it would have done.
    pub(super) fn proved(
        &mut self,
        ground: &dyn super::RegionGround,
        query: Query,
        reuse: Reuse,
        flood: impl FnOnce(&mut Self) -> (Option<bool>, u32),
    ) -> Option<bool> {
        let kept = match reuse {
            Reuse::Any => self.known_reach(query).map(Some),
            Reuse::Within(limit) => self
                .proofs
                .get_steps(query)
                // A ray between other endpoints in these regions says
                // nothing about the flood's cost for this bounded query.
                .filter(|&(_, steps)| steps != u32::MAX)
                .map(|(answer, steps)| (steps <= limit).then_some(answer)),
            Reuse::Reachable => self
                .known_reach(query)
                .filter(|&reachable| reachable)
                .map(Some),
        };
        if let Some(answer) = kept {
            return answer;
        }
        let (answer, steps) = flood(self);
        if let Some(reachable) = answer
            && ground.available()
        {
            self.proofs.insert(query, reachable, steps);
        }
        answer
    }

    pub(super) fn known_reach(&self, query: Query) -> Option<bool> {
        let Query(player, from, to) = query;
        if from == to {
            let gate = self.pending[&from.0].gates[usize::from(from.1) - 1];
            return Some(!self.locked(gate));
        }
        if let Some(proof) = self
            .proofs
            .sparse
            .iter()
            .find(|proof| proof.key == (player, from))
        {
            return Some(
                proof
                    .chunks
                    .get(&to.0)
                    .is_some_and(|labels| labels.contains(&to.1)),
            );
        }
        self.proofs.get(query)
    }
}

impl Regions {
    /// A bounded optional certificate. Exhaustion is unknown, never a proof
    /// of disconnection. The node allowance counts cached labels too, so
    /// warming changes cost but cannot change the returned verdict.
    pub fn reachable_bounded(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
        limit: u32,
    ) -> RegionReachability {
        if limit == 0 {
            return RegionReachability::Unknown;
        }
        if self
            .current_query(player, from, to)
            .and_then(|query| self.proofs.get_steps(query))
            .is_some_and(|(reachable, steps)| !reachable && steps <= limit)
        {
            return RegionReachability::Unreachable;
        }
        let distance = (i64::from(from.x) - i64::from(to.x))
            .abs()
            .max((i64::from(from.y) - i64::from(to.y)).abs());
        if distance <= i64::from(limit) * i64::from(CHUNK)
            && self.clear_ray(ground, player, from, to)
        {
            return RegionReachability::Straight;
        }
        match self.lazy_reachable_bounded(ground, player, from, to, limit) {
            None => RegionReachability::Unknown,
            Some(false) => RegionReachability::Unreachable,
            Some(true) => RegionReachability::Connected,
        }
    }

    /// Retain a failed route only when today's directed graph confirms the
    /// disconnection. A route may also fail at a refined endpoint or after
    /// exhausting its work allowance; neither establishes disconnection.
    pub fn remember_failed_route(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
        limit: u32,
    ) {
        let Some(start) = self.lazy_node(ground, from) else {
            return;
        };
        let Some(goal) = self.lazy_node(ground, to) else {
            return;
        };
        let query = Query(player, start, goal);
        if self.proofs.refusal(query).is_none() {
            let refused =
                self.lazy_reachable_bounded(ground, player, from, to, limit) == Some(false);
            if ground.available() {
                self.proofs.keep_refusal(query, refused);
            }
        }
    }

    /// Transfer a current atlas proof to the directed region pair. A player
    /// can reach any other tile in either ordinary local label using only
    /// its reversible edges. Gate endpoints use the player-specific proof.
    pub fn remember_certified_disconnection(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        planner: &super::super::RoutePlanner,
        overlay: &crate::ResourceOverlay,
    ) -> bool {
        let Some(from) = planner.certified_disconnection(overlay) else {
            return false;
        };
        let to = planner.destination();
        let Some(start) = self.lazy_node(ground, from) else {
            return false;
        };
        let Some(goal) = self.lazy_node(ground, to) else {
            return false;
        };
        if start == goal
            || [start, goal]
                .into_iter()
                .any(|(chunk, label)| self.pending[&chunk].gates[usize::from(label) - 1].is_some())
            || !ground.available()
        {
            return false;
        }
        self.proofs.keep_refusal(Query(player, start, goal), true);
        true
    }

    /// The remembered disconnection is shared by every walker in the same
    /// start region. A destination beside reachable ground still gets its
    /// endpoint refinement, so check its immediate neighbours only.
    pub fn cached_route_refusal(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
        limit: u32,
    ) -> bool {
        !self.proofs.refusals.is_empty()
            && self
                .current_query(player, from, to)
                .is_some_and(|query| self.proofs.refusal(query) == Some(true))
            && !self.may_reach_beside(ground, player, from, to, limit)
    }

    /// Once the target is proved disconnected, a substitute contact can use
    /// one of its eight neighbours. They have smaller squared
    /// distance than any other tile. An unknown neighbour leaves refinement
    /// available, as does a reachable one.
    pub fn may_reach_beside(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
        limit: u32,
    ) -> bool {
        let disconnected = self.lazy_node(ground, to);
        label::NEIGHBOURS.into_iter().any(|(dx, dy)| {
            let beside = TileCoord::new(to.x.saturating_add(dx), to.y.saturating_add(dy));
            let Some(node) = self.lazy_node(ground, beside) else {
                return false;
            };
            Some(node) != disconnected
                && self.pending[&node.0].gates[usize::from(node.1) - 1].is_none()
                && self.lazy_reachable_bounded(ground, player, from, beside, limit) != Some(false)
        })
    }
}
