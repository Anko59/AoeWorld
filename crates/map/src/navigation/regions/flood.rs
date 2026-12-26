//! The bidirectional region flood behind every lazy verdict, and the chunks
//! each verdict read: its witness (`witness.rs`). A "reachable" verdict
//! read only the chunks of the path it found; an "unreachable" one read the
//! side that ran dry and the crossings out of it. A flood that ran out of
//! allowance proves nothing and names nothing.
use super::proofs::{Query, Reuse};
use super::{RegionGround, RegionReachability, Regions, label, witness::Witness};
use aoe_core::TileCoord;
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Node = (u32, u16);

/// One flood's verdict, its steps, and the chunks its verdict depends on.
pub(super) struct Flood {
    pub(super) answer: Option<bool>,
    pub(super) steps: u32,
    pub(super) read: Vec<u32>,
}

/// What one frontier search has learned about where its start can go. A
/// node that reaches an unreachable goal is unreachable too (one-way gates
/// included: otherwise the goal would be reachable through it), and a start
/// side that ran dry is the start's whole reach (#978: an unreachable target
/// had every candidate re-explore the same landmass).
#[derive(Default)]
pub(super) struct Reach {
    pub(super) known: BTreeMap<Node, bool>,
    pub(super) all: Option<BTreeSet<Node>>,
}

impl Reach {
    pub(super) fn answer(&self, node: Node) -> Option<bool> {
        self.known
            .get(&node)
            .copied()
            .or_else(|| self.all.as_ref().map(|all| all.contains(&node)))
    }
}

pub(super) fn squared(a: TileCoord, b: TileCoord) -> i64 {
    let (dx, dy) = (
        i64::from(a.x) - i64::from(b.x),
        i64::from(a.y) - i64::from(b.y),
    );
    dx * dx + dy * dy
}

/// The chunks from `node` back to the root of its side, by parent links.
fn path_chunks(parents: &BTreeMap<Node, Node>, mut node: Node, read: &mut Vec<u32>) {
    loop {
        read.push(node.0);
        match parents.get(&node) {
            Some(&parent) if parent != node => node = parent,
            _ => return,
        }
    }
}

impl Regions {
    /// `connected`, answered from and adding to what `reach` already knows.
    pub(super) fn connected_learning(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        (start, goal): (Node, Node),
        reach: &mut Reach,
    ) -> bool {
        if let Some(answer) = reach.answer(goal) {
            return answer;
        }
        let answer = self
            .proved(
                ground,
                Query(player, start, goal),
                Reuse::Reachable,
                |regions| {
                    regions.connected_bounded(ground, player, start, goal, None, Some(&mut *reach))
                },
            )
            .unwrap_or(false);
        reach.known.insert(goal, answer);
        answer
    }

    pub(super) fn connected_bounded(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        start: Node,
        goal: Node,
        remaining: Option<u32>,
        reach: Option<&mut Reach>,
    ) -> Flood {
        self.advance_flood(ground, Query(player, start, goal), remaining, reach, None)
    }

    fn advance_flood(
        &mut self,
        ground: &dyn RegionGround,
        Query(player, start, goal): Query,
        mut remaining: Option<u32>,
        reach: Option<&mut Reach>,
        mut walk: Option<&mut Walk>,
    ) -> Flood {
        // The endpoints' chunks hold the query's labels and gates.
        let ends = vec![start.0, goal.0];
        let verdict = |answer, steps, read| Flood {
            answer: Some(answer),
            steps,
            read,
        };
        if !self.allowed_node(player, start, start) {
            return verdict(false, 0, ends);
        }
        if start == goal {
            return verdict(true, 0, ends);
        }
        if !self.allowed_node(player, goal, start) {
            return verdict(false, 0, ends);
        }
        // Each side's nodes with the node that found them (a root, itself).
        let Search {
            mut seen,
            mut queues,
            mut turn,
        } = walk
            .as_mut()
            .and_then(|w| w.search.take())
            .unwrap_or_else(|| Search {
                seen: [
                    BTreeMap::from([(start, start)]),
                    BTreeMap::from([(goal, goal)]),
                ],
                queues: [BTreeSet::from([(0, start)]), BTreeSet::from([(0, goal)])],
                turn: 0,
            });
        let targets = [
            label::origin(self.key(goal.0)),
            label::origin(self.key(start.0)),
        ];
        let mut expanded = Vec::new();
        while ground.available() && !queues[0].is_empty() && !queues[1].is_empty() {
            if let Some(left) = &mut remaining {
                if *left == 0 {
                    let mut read = ends;
                    read.extend(self.proofs.stamps.dilated(expanded));
                    if let Some(walk) = walk {
                        walk.read
                            .push(self.proofs.stamps.witness(std::mem::take(&mut read)));
                        walk.search = Some(Search { seen, queues, turn });
                    }
                    return Flood {
                        answer: None,
                        steps: turn,
                        read,
                    };
                }
                *left -= 1;
            }
            let side = (turn % 2) as usize;
            turn += 1;
            let Some((_, node)) = queues[side].pop_first() else {
                break;
            };
            if walk.is_some() {
                // A dense census may have moved pending labels between visits.
                self.load(ground, node.0);
            }
            if remaining.is_some() {
                expanded.push(node.0);
            }
            self.stats.searched += 1;
            for next in self.adjacent(ground, player, node, start, side == 1) {
                if seen[1 - side].contains_key(&next) {
                    let mut read = ends;
                    path_chunks(&seen[side], node, &mut read);
                    path_chunks(&seen[1 - side], next, &mut read);
                    return verdict(true, turn, read);
                }
                if let std::collections::btree_map::Entry::Vacant(entry) = seen[side].entry(next) {
                    entry.insert(node);
                    let near = label::origin(self.key(next.0));
                    queues[side].insert((squared(near, targets[side]), next));
                }
            }
        }
        // Only a side that ran dry proves anything; unavailable ground does
        // not (and is never kept). The dry side is closed: its verdict reads
        // its own chunks and every crossing out of them.
        let dry = (0..2).find(|&side| queues[side].is_empty());
        let mut read = ends;
        if let Some(side) = dry {
            let chunks: BTreeSet<u32> = seen[side].keys().map(|&(chunk, _)| chunk).collect();
            read.extend(self.proofs.stamps.dilated(chunks));
        }
        if let Some(reach) = reach
            && dry.is_some()
        {
            let [forward, backward] = seen;
            reach
                .known
                .extend(backward.into_keys().map(|node| (node, false)));
            if queues[0].is_empty() {
                reach.all = Some(forward.into_keys().collect());
            }
        }
        verdict(false, turn, read)
    }
}

#[derive(Debug)]
struct Search {
    seen: [BTreeMap<Node, Node>; 2],
    queues: [BTreeSet<(i64, Node)>; 2],
    turn: u32,
}

#[derive(Debug, Default)]
pub(super) struct Walk {
    tick: Option<u64>,
    search: Option<Search>,
    read: Vec<Witness>,
    answer: Option<bool>,
}

impl Regions {
    /// Whether a finished `resume_walk` proved that no way leads from `from`
    /// to `to`, on ground that has not changed since. It reads no tile between
    /// them, so whoever asks again asks this first.
    pub fn walk_refused(&mut self, player: u32, from: TileCoord, to: TileCoord, tick: u64) -> bool {
        let Some(query) = self.current_query(player, from, to) else {
            return false;
        };
        let Some(walk) = self.walks.get_mut(&query) else {
            return false;
        };
        let stamps = &self.proofs.stamps;
        let refused = walk.answer == Some(false)
            && walk
                .read
                .iter_mut()
                .all(|witness| stamps.hold(witness).is_some());
        if refused {
            walk.tick = Some(tick);
            self.proofs.counts.hits += 1;
        }
        refused
    }

    /// Advance one directed walk by at most one slice per tick, including
    /// when several workers share the same region pair. Ordinary route
    /// certificates neither consume nor advance this management work.
    pub fn resume_walk(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: TileCoord,
        limit: u32,
        tick: u64,
    ) -> RegionReachability {
        use RegionReachability::{Connected, Unknown, Unreachable};
        // Short walks already tried a ray. Preserve the longer straight
        // shortcut from reachable_bounded without repeating short rays.
        let span = from.x.abs_diff(to.x).max(from.y.abs_diff(to.y));
        if span > (super::SUPER * super::CHUNK) as u32
            && span <= limit.saturating_mul(super::CHUNK as u32)
            && self.clear_ray(ground, player, from, to)
        {
            return RegionReachability::Straight;
        }
        let endpoints = self.lazy_node(ground, from).zip(self.lazy_node(ground, to));
        if !ground.available() {
            return Unknown;
        }
        let Some((start, goal)) = endpoints else {
            return Unreachable;
        };
        let query = Query(player, start, goal);
        // Retire abandoned walks without evicting another active query.
        const IDLE_TICKS: u64 = 4096;
        if tick.saturating_sub(self.walk_cleanup) >= IDLE_TICKS {
            self.walk_cleanup = tick;
            self.walks.retain(|_, walk| {
                walk.tick
                    .is_some_and(|last| tick.saturating_sub(last) <= IDLE_TICKS)
            });
        }
        let mut walk = self
            .walks
            .remove(&query)
            .and_then(|mut walk| {
                walk.read
                    .iter_mut()
                    .all(|w| self.proofs.stamps.hold(w).is_some())
                    .then_some(walk)
            })
            .unwrap_or_default();
        if walk.answer.is_none()
            && walk.search.is_none()
            && self.on_other_land(ground, query, [from, to])
        {
            walk.answer = Some(false);
            walk.read = vec![self.proofs.stamps.whole()];
        }
        if walk.answer.is_none() && walk.tick != Some(tick) {
            if walk.search.is_none() {
                self.proofs.counts.floods += 1;
            }
            let flood = self.advance_flood(ground, query, Some(limit), None, Some(&mut walk));
            if !ground.available() {
                return Unknown;
            }
            if let Some(answer) = flood.answer {
                walk.answer = Some(answer);
                walk.read = vec![self.proofs.stamps.witness(flood.read)];
            }
        }
        walk.tick = Some(tick);
        let answer = walk.answer;
        self.walks.insert(query, walk);
        match answer {
            Some(true) => Connected,
            Some(false) => Unreachable,
            None => Unknown,
        }
    }
}
