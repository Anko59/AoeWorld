//! Exact directed answers shared by walkers and contacts on the same regions.
use super::{Regions, label, sparse::ReachableChunks};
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
}

#[derive(Debug)]
struct SparseProof {
    key: (u32, Node),
    chunks: Arc<ReachableChunks>,
    frontier: Option<(TileCoord, TileCoord)>,
}

#[derive(Debug, Default)]
pub(super) struct Proofs {
    generation: u64,
    slots: Box<[Option<Proof>]>,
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
        let proof = self.slots.get(query.slot())?.as_ref()?;
        (proof.generation == self.generation && proof.query == query).then_some(proof.reachable)
    }

    pub(super) fn insert(&mut self, query: Query, reachable: bool) {
        if self.slots.is_empty() {
            self.slots = vec![None; SLOTS].into_boxed_slice();
        }
        self.slots[query.slot()] = Some(Proof {
            query,
            generation: self.generation,
            reachable,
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
