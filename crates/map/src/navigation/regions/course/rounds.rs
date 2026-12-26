//! The regions round a place in the order a walk reaches them: what a scout
//! asks. One step reads one region of a chunk, where a search over tiles
//! reads its thousand tiles.
use super::super::flood::Node;
use super::super::{CELLS, CHUNK, RegionGround, Regions, label};
use crate::navigation::heuristic;
use aoe_core::TileCoord;
use std::collections::BTreeSet;
use std::collections::btree_map::{BTreeMap, Entry};

/// A walk over the regions round a place, taken up where it was left. It
/// remembers tiles, not labels, as the ground may change between two steps:
/// a region was seen when it holds a tile that one was entered by.
#[derive(Clone, Debug)]
pub struct Rounds {
    player: u32,
    start: TileCoord,
    /// Ways found and not yet gone, the cheapest first: cost, y, x.
    open: BTreeSet<(u64, i32, i32)>,
    seen: BTreeMap<u32, Seen>,
    last: Option<(u64, TileCoord)>,
    /// A digest of all steps so far.
    trail: u64,
}

/// What was seen of a chunk: its ground at that time and the ways into it.
#[derive(Clone, Debug)]
struct Seen {
    ground: u64,
    entries: Vec<(u64, TileCoord)>,
}

/// What decides the next step of a walk: a digest of the regions seen in their
/// order, the last of them, and the ways open.
pub type RoundsState<'a> = (u64, Option<(u64, TileCoord)>, &'a BTreeSet<(u64, i32, i32)>);

fn mix(digest: u64, value: u64) -> u64 {
    (digest ^ value)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
        .rotate_left(29)
}

/// A region reached: what the way there costs and the tile it is entered by.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RegionVisit {
    pub cost: u64,
    pub entry: TileCoord,
    pub chunk: (i32, i32),
    label: u16,
}

impl Rounds {
    pub fn new(player: u32, start: TileCoord) -> Self {
        Self {
            player,
            start,
            open: BTreeSet::from([(0, start.y, start.x)]),
            seen: BTreeMap::new(),
            last: None,
            trail: 0,
        }
    }

    pub fn start(&self) -> TileCoord {
        self.start
    }

    pub fn state(&self) -> RoundsState<'_> {
        (self.trail, self.last, &self.open)
    }

    fn note(&mut self, (cost, at): (u64, TileCoord)) {
        let tile = u64::from(at.x as u32) << 32 | u64::from(at.y as u32);
        self.trail = mix(mix(self.trail, cost), tile);
    }
}

impl Regions {
    /// The next region of `rounds`, the cheapest to walk to; `None` when every
    /// region that can be reached was seen. Only chunks that are `known` are
    /// entered. Ground that changed behind the walk is read again at its end,
    /// so changes never hold it up.
    pub fn next_round(
        &mut self,
        ground: &dyn RegionGround,
        rounds: &mut Rounds,
        known: &dyn Fn((i32, i32)) -> bool,
    ) -> Option<RegionVisit> {
        let start = self.lazy_node(ground, rounds.start)?;
        if let Some((cost, at)) = rounds.last.take()
            && let Some(node) = self.lazy_node(ground, at)
        {
            for (next, tile) in self.beside(ground, rounds.player, (node, at), start) {
                if !self.was_seen(rounds, next) && known(self.key(next.0)) {
                    let cost = cost + heuristic(at, tile);
                    rounds.open.insert((cost, tile.y, tile.x));
                }
            }
        }
        loop {
            let Some((cost, y, x)) = rounds.open.pop_first() else {
                if self.reopen(ground, rounds) {
                    continue;
                }
                return None;
            };
            let entry = TileCoord::new(x, y);
            let Some(node) = self.lazy_node(ground, entry) else {
                continue;
            };
            if self.was_seen(rounds, node) {
                continue;
            }
            match rounds.seen.entry(node.0) {
                Entry::Occupied(mut seen) => seen.get_mut().entries.push((cost, entry)),
                Entry::Vacant(place) => {
                    place.insert(Seen {
                        ground: self.ground_of(node.0),
                        entries: vec![(cost, entry)],
                    });
                }
            }
            rounds.note((cost, entry));
            rounds.last = Some((cost, entry));
            return Some(RegionVisit {
                cost,
                entry,
                chunk: self.key(node.0),
                label: node.1,
            });
        }
    }

    /// Whether the walk entered `node`, whose chunk is loaded, as it is now.
    fn was_seen(&self, rounds: &Rounds, (chunk, own): Node) -> bool {
        let labels = &self.pending[&chunk].labels;
        rounds.seen.get(&chunk).is_some_and(|seen| {
            let mut entries = seen.entries.iter();
            entries.any(|&(_, at)| labels.at(label::index(at)) == own)
        })
    }

    /// The labels of a loaded chunk and who may pass its gates, in one number.
    fn ground_of(&self, chunk: u32) -> u64 {
        let chunk = &self.pending[&chunk];
        let mut digest = chunk.signature;
        for gate in chunk.gates.iter().flatten() {
            let (owner, open, locked) = self.gate_access.get(gate).copied().unwrap_or_default();
            let access = u64::from(owner) << 2 | u64::from(open) << 1 | u64::from(locked);
            digest = mix(mix(digest, u64::from(*gate)), access);
        }
        digest
    }

    /// Takes up again the regions in and beside chunks that changed since they
    /// were seen: a way may lead on from them now. False when none changed.
    fn reopen(&mut self, ground: &dyn RegionGround, rounds: &mut Rounds) -> bool {
        let seen: Vec<_> = rounds.seen.iter().map(|(&at, s)| (at, s.ground)).collect();
        let mut again = BTreeSet::new();
        for (chunk, before) in seen {
            self.load(ground, chunk);
            if self.ground_of(chunk) != before {
                let (x, y) = self.key(chunk);
                again.extend((y - 1..=y + 1).flat_map(|y| (x - 1..=x + 1).map(move |x| (x, y))));
            }
        }
        for (x, y) in again {
            let tile = TileCoord::new(x * CHUNK, y * CHUNK);
            let Some(seen) = self.chunk_of(tile).and_then(|at| rounds.seen.remove(&at)) else {
                continue;
            };
            for (cost, at) in seen.entries {
                rounds.note((cost, at));
                rounds.open.insert((cost, at.y, at.x));
            }
        }
        !rounds.open.is_empty()
    }

    /// Whether `tile` lies in the region just visited.
    pub fn visited(&self, visit: &RegionVisit, tile: TileCoord) -> bool {
        self.chunk_of(tile)
            .filter(|&chunk| self.key(chunk) == visit.chunk)
            .and_then(|chunk| self.pending.get(&chunk))
            .is_some_and(|chunk| chunk.labels.at(label::index(tile)) == visit.label)
    }

    /// The regions a walk from `at` in `node` can go on to, each with the
    /// nearest tile it enters by.
    fn beside(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        (node, at): (Node, TileCoord),
        start: Node,
    ) -> BTreeMap<Node, TileCoord> {
        let mut out = self.crossings(ground, node, at, at);
        let open = self.adjacent(ground, player, node, start, false);
        out.retain(|next, _| open.contains(next));
        for next in open {
            // A gate and the ground beside it are regions of one chunk.
            if next.0 == node.0
                && let Some(tile) = self.nearest_of(next, at)
            {
                out.insert(next, tile);
            }
        }
        out
    }

    fn nearest_of(&self, (chunk, own): Node, at: TileCoord) -> Option<TileCoord> {
        let origin = label::origin(self.key(chunk));
        let labels = &self.pending.get(&chunk)?.labels;
        (0..CELLS)
            .filter(|&cell| labels.at(cell) == own)
            .map(|cell| {
                let (x, y) = (cell as i32 % CHUNK, cell as i32 / CHUNK);
                TileCoord::new(origin.x + x, origin.y + y)
            })
            .min_by_key(|&tile| (heuristic(at, tile), tile.y, tile.x))
    }
}
