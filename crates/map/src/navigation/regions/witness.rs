//! Versioned chunks (#1524 W4 item 1). Every 32-tile chunk carries the stamp
//! of its last ground or gate edit; every kept answer carries the chunks it
//! read, its witness. An answer stands while none of them changed since it
//! was proved, so an edit elsewhere on the map no longer drops it, as one
//! global generation did (#978: in a busy game some ground changes nearly
//! every tick).
//!
//! The stamps are a pure cache of edit order: they never reach a hash, and
//! an answer they keep is the answer a fresh search on today's ground gives.
use super::SUPER;

/// Witnesses that read more chunks keep only their super-chunks: coarser,
/// but a continent-wide flood then costs a few words instead of a list.
const FINE_LIMIT: usize = 512;

/// The chunks an answer read, and the edit clock when it last held.
#[derive(Clone, Debug)]
pub(super) struct Witness {
    stamp: u64,
    shape: Shape,
}

#[derive(Clone, Debug)]
enum Shape {
    /// Super-chunks read, each with the end of its chunks in `chunks`.
    Fine {
        supers: Box<[(u32, u32)]>,
        chunks: Box<[u32]>,
    },
    /// Only the super-chunks: any edit inside one voids the answer.
    Coarse(Box<[u32]>),
    /// Proved from map-wide state: any edit anywhere voids the answer.
    Whole,
}

/// The edit clock of one region layer.
#[derive(Debug, Default)]
pub(super) struct Stamps {
    /// Edits so far; a witness taken at `clock` has seen every one of them.
    clock: u64,
    /// Witnesses taken before this are void: everything changed at once.
    floor: u64,
    chunks: Vec<u64>,
    supers: Vec<u64>,
    chunks_x: i32,
    chunks_y: i32,
}

impl Stamps {
    pub(super) fn new(chunks_x: i32, chunks_y: i32) -> Self {
        Self {
            chunks_x,
            chunks_y,
            ..Self::default()
        }
    }

    fn super_of(&self, chunk: u32) -> u32 {
        let (cx, cy) = (chunk as i32 % self.chunks_x, chunk as i32 / self.chunks_x);
        let supers_x = (self.chunks_x + SUPER - 1) / SUPER;
        ((cy / SUPER) * supers_x + cx / SUPER) as u32
    }

    /// One edit that changed `chunks`. The stamp arrays are allocated by the
    /// first edit, so a layer nothing edits carries none.
    pub(super) fn edit(&mut self, chunks: impl IntoIterator<Item = u32>) {
        self.clock += 1;
        if self.chunks.is_empty() {
            let count = (self.chunks_x * self.chunks_y).max(0) as usize;
            let supers_x = (self.chunks_x + SUPER - 1) / SUPER;
            let supers_y = (self.chunks_y + SUPER - 1) / SUPER;
            self.chunks = vec![0; count];
            self.supers = vec![0; (supers_x * supers_y).max(0) as usize];
        }
        for chunk in chunks {
            let at = self.super_of(chunk) as usize;
            if let Some(stamp) = self.chunks.get_mut(chunk as usize) {
                *stamp = self.clock;
                self.supers[at] = self.clock;
            }
        }
    }

    /// Everything may have changed: every witness taken so far is void.
    pub(super) fn edit_all(&mut self) {
        self.clock += 1;
        self.floor = self.clock;
    }

    /// `chunks` and their eight neighbours: what a closed set of regions read
    /// besides itself (a crossing into a neighbour that is blocked, or whose
    /// labels another edit could join, is not in the set).
    pub(super) fn dilated(&self, chunks: impl IntoIterator<Item = u32>) -> Vec<u32> {
        let mut out = Vec::new();
        for chunk in chunks {
            let (cx, cy) = (chunk as i32 % self.chunks_x, chunk as i32 / self.chunks_x);
            for y in (cy - 1).max(0)..=(cy + 1).min(self.chunks_y - 1) {
                for x in (cx - 1).max(0)..=(cx + 1).min(self.chunks_x - 1) {
                    out.push((y * self.chunks_x + x) as u32);
                }
            }
        }
        out
    }

    /// A witness of `chunks` (any order, repeats allowed) at today's clock.
    pub(super) fn witness(&self, chunks: Vec<u32>) -> Witness {
        let mut keyed: Vec<(u32, u32)> = chunks
            .into_iter()
            .map(|chunk| (self.super_of(chunk), chunk))
            .collect();
        keyed.sort_unstable();
        keyed.dedup();
        let shape = if keyed.len() > FINE_LIMIT {
            let mut supers: Vec<u32> = keyed.iter().map(|&(at, _)| at).collect();
            supers.dedup();
            Shape::Coarse(supers.into_boxed_slice())
        } else {
            let mut supers: Vec<(u32, u32)> = Vec::new();
            for (index, &(at, _)) in keyed.iter().enumerate() {
                match supers.last_mut() {
                    Some((last, end)) if *last == at => *end = index as u32 + 1,
                    _ => supers.push((at, index as u32 + 1)),
                }
            }
            Shape::Fine {
                supers: supers.into_boxed_slice(),
                chunks: keyed.into_iter().map(|(_, chunk)| chunk).collect(),
            }
        };
        Witness {
            stamp: self.clock,
            shape,
        }
    }

    /// A witness that any edit voids, for answers proved from map-wide state.
    pub(super) fn whole(&self) -> Witness {
        Witness {
            stamp: self.clock,
            shape: Shape::Whole,
        }
    }

    fn changed(&self, stamps: &[u64], at: u32, since: u64) -> bool {
        stamps.get(at as usize).is_some_and(|&stamp| stamp > since)
    }

    /// True while nothing `witness` read has changed.
    #[cfg(test)]
    pub(super) fn current(&self, witness: &mut Witness) -> bool {
        self.hold(witness).is_some()
    }

    /// `Some` while nothing `witness` read has changed: `Some(true)` when
    /// edits elsewhere came since it was last asked (one global generation
    /// would have dropped it). A witness that holds is moved to today's
    /// clock, so the next check costs nothing until another edit.
    pub(super) fn hold(&self, witness: &mut Witness) -> Option<bool> {
        if witness.stamp < self.floor {
            return None;
        }
        if witness.stamp >= self.clock {
            return Some(false);
        }
        let since = witness.stamp;
        let held = match &witness.shape {
            Shape::Whole => false,
            Shape::Coarse(supers) => supers
                .iter()
                .all(|&at| !self.changed(&self.supers, at, since)),
            Shape::Fine { supers, chunks } => {
                let mut start = 0;
                supers.iter().all(|&(at, end)| {
                    let range = start as usize..end as usize;
                    start = end;
                    !self.changed(&self.supers, at, since)
                        || chunks[range]
                            .iter()
                            .all(|&chunk| !self.changed(&self.chunks, chunk, since))
                })
            }
        };
        if held {
            witness.stamp = self.clock;
        }
        held.then_some(true)
    }
}

// ---- The kept answers of one region layer, each with its witness. ----

pub(super) use super::flood::Node;
use super::sparse::ReachableChunks;
use aoe_core::TileCoord;
use std::collections::BTreeSet;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

const SLOTS: usize = 2048;

/// A start's closed reach and the chunks it read.
type KeptReach = (Arc<BTreeSet<Node>>, Witness);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) struct Query(pub(super) u32, pub(super) Node, pub(super) Node);

impl Query {
    pub(super) fn slot(self) -> usize {
        let mut hash = DefaultHasher::new();
        self.hash(&mut hash);
        hash.finish() as usize % SLOTS
    }
}

#[derive(Clone, Debug)]
struct Proof {
    query: Query,
    witness: Witness,
    reachable: bool,
    /// Flood steps the answer took (`u32::MAX`: not a flood's): a bounded
    /// lookup may reuse it only within its own allowance.
    steps: u32,
}

/// A failed route's directed region verdict, proved either way: a search
/// that ran out of allowance is never kept (rule 3 of #1524).
#[derive(Clone, Debug)]
pub(super) struct RouteRefusal {
    query: Query,
    witness: Witness,
    disconnected: bool,
}

#[derive(Debug)]
pub(super) struct SparseProof {
    key: (u32, Node),
    pub(super) chunks: Arc<ReachableChunks>,
    witness: Witness,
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

/// Kept answers, each valid while its witness holds (`witness.rs`).
#[derive(Debug)]
pub(super) struct Proofs {
    pub(super) stamps: Stamps,
    slots: Box<[Option<Proof>]>,
    exhausted: Box<[Option<(Query, u32, Witness)>]>,
    /// Disconnections checked after an actual route refusal. Separate slots
    /// keep successful movement queries from evicting route refusals.
    pub(super) refusals: Box<[Option<RouteRefusal>]>,
    /// A start's whole reach per player, as a frontier walk learned it: the
    /// next walk from it reads its own chunks only (#1179).
    reaches: super::RegionCache<(u32, Node), KeptReach>,
    pub(super) sparse: Vec<SparseProof>,
    pub(super) counts: ProofCounts,
}

/// How kept answers fared; summed into `RegionStats`.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct ProofCounts {
    pub(super) hits: u64,
    pub(super) stale: u64,
    pub(super) kept: u64,
    pub(super) floods: u64,
    pub(super) refusal_asked: u64,
    pub(super) refusal_hits: u64,
    pub(super) refusal_stale: u64,
    pub(super) refusals_kept: u64,
    /// Hits on answers that edits elsewhere would have dropped before.
    pub(super) survived: u64,
    pub(super) refusal_survived: u64,
}

impl Proofs {
    pub(super) fn new(chunks_x: i32, chunks_y: i32) -> Self {
        Self {
            stamps: Stamps::new(chunks_x, chunks_y),
            slots: Box::default(),
            exhausted: Box::default(),
            refusals: Box::default(),
            reaches: Default::default(),
            sparse: Vec::new(),
            counts: ProofCounts::default(),
        }
    }

    /// Ground in `chunks` changed: answers that read them lapse when next
    /// asked; every other answer stands.
    pub(super) fn edit(&mut self, chunks: impl IntoIterator<Item = u32>) {
        self.stamps.edit(chunks);
    }

    /// Everything may have changed.
    pub(super) fn edit_all(&mut self) {
        self.stamps.edit_all();
        self.reaches.clear();
        self.sparse.clear();
    }

    pub(super) fn sparse_reach(
        &mut self,
        player: u32,
        start: Node,
    ) -> Option<Arc<ReachableChunks>> {
        self.current_sparse(player, start)
            .map(|at| self.sparse[at].chunks.clone())
    }

    /// The index of the current sparse proof from `start`; a stale one is dropped.
    pub(super) fn current_sparse(&mut self, player: u32, start: Node) -> Option<usize> {
        let at = self
            .sparse
            .iter()
            .position(|proof| proof.key == (player, start))?;
        if let Some(survived) = self.stamps.hold(&mut self.sparse[at].witness) {
            self.counts.hits += 1;
            self.counts.survived += u64::from(survived);
            return Some(at);
        }
        self.counts.stale += 1;
        self.sparse.remove(at);
        None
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
        let witness = self
            .stamps
            .witness(self.stamps.dilated(reached.keys().copied()));
        self.counts.kept += 1;
        self.sparse.push(SparseProof {
            key: (player, start),
            chunks: reached,
            witness,
            frontier: None,
        });
    }

    pub(super) fn sparse_frontier(
        &mut self,
        player: u32,
        start: Node,
        goal: TileCoord,
    ) -> Option<TileCoord> {
        let at = self.current_sparse(player, start)?;
        let (target, frontier) = self.sparse[at].frontier?;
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

    pub(super) fn reach(&mut self, player: u32, start: Node) -> Option<Arc<BTreeSet<Node>>> {
        let (all, witness) = self.reaches.get_mut(&(player, start))?;
        if let Some(survived) = self.stamps.hold(witness) {
            self.counts.hits += 1;
            self.counts.survived += u64::from(survived);
            return Some(all.clone());
        }
        self.counts.stale += 1;
        self.reaches.remove(&(player, start));
        None
    }

    /// `all` is a start's closed reach: it read its own chunks and the
    /// crossings out of them.
    pub(super) fn keep_reach(&mut self, player: u32, start: Node, all: Arc<BTreeSet<Node>>) {
        let witness = self
            .stamps
            .witness(self.stamps.dilated(all.iter().map(|&(chunk, _)| chunk)));
        self.counts.kept += 1;
        self.reaches.insert((player, start), (all, witness));
    }

    pub(super) fn get(&mut self, query: Query) -> Option<bool> {
        self.get_steps(query).map(|(reachable, _)| reachable)
    }

    /// Running out of nodes says nothing about connectivity. It does tell
    /// the next fighter how far this exact search gets with the same or a
    /// smaller budget, until a chunk at either end or along its frontier changes.
    pub(super) fn exhausted(&mut self, query: Query, limit: u32) -> bool {
        let Some(Some((key, steps, witness))) = self.exhausted.get_mut(query.slot()) else {
            return false;
        };
        *key == query && limit <= *steps && self.stamps.hold(witness).is_some()
    }

    pub(super) fn exhaust(&mut self, query: Query, limit: u32, read: Vec<u32>) {
        if self.exhausted.is_empty() {
            self.exhausted = vec![None; SLOTS].into_boxed_slice();
        }
        let witness = self.stamps.witness(read);
        self.exhausted[query.slot()] = Some((query, limit, witness));
    }

    pub(super) fn get_steps(&mut self, query: Query) -> Option<(bool, u32)> {
        let slot = self.slots.get_mut(query.slot())?;
        let proof = slot.as_mut().filter(|proof| proof.query == query)?;
        if let Some(survived) = self.stamps.hold(&mut proof.witness) {
            self.counts.hits += 1;
            self.counts.survived += u64::from(survived);
            return Some((proof.reachable, proof.steps));
        }
        self.counts.stale += 1;
        *slot = None;
        None
    }

    /// The witness of the kept proof of `query`, if it is current.
    pub(super) fn witness_of(&mut self, query: Query) -> Option<Witness> {
        let proof = self.slots.get_mut(query.slot())?.as_mut()?;
        (proof.query == query && self.stamps.hold(&mut proof.witness).is_some())
            .then(|| proof.witness.clone())
    }

    pub(super) fn refusal(&mut self, query: Query) -> Option<bool> {
        self.counts.refusal_asked += 1;
        let slot = self.refusals.get_mut(query.slot())?;
        let entry = slot.as_mut().filter(|entry| entry.query == query)?;
        if let Some(survived) = self.stamps.hold(&mut entry.witness) {
            self.counts.refusal_hits += 1;
            self.counts.refusal_survived += u64::from(survived);
            return Some(entry.disconnected);
        }
        self.counts.refusal_stale += 1;
        *slot = None;
        None
    }

    pub(super) fn keep_refusal(&mut self, query: Query, refused: bool, witness: Witness) {
        if self.refusals.is_empty() {
            self.refusals = vec![None; SLOTS].into_boxed_slice();
        }
        self.counts.refusals_kept += 1;
        self.refusals[query.slot()] = Some(RouteRefusal {
            query,
            witness,
            disconnected: refused,
        });
    }

    pub(super) fn insert(&mut self, query: Query, reachable: bool, steps: u32, witness: Witness) {
        if self.slots.is_empty() {
            self.slots = vec![None; SLOTS].into_boxed_slice();
        }
        self.counts.kept += 1;
        self.slots[query.slot()] = Some(Proof {
            query,
            witness,
            reachable,
            steps,
        });
    }
}
