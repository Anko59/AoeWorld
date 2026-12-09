//! The bidirectional region flood behind every lazy verdict, and the chunks
//! each verdict read: its witness (`witness.rs`). A "reachable" verdict
//! read only the chunks of the path it found; an "unreachable" one read the
//! side that ran dry and the crossings out of it. A flood that ran out of
//! allowance proves nothing and names nothing.
use super::proofs::{Query, Reuse};
use super::{RegionGround, Regions, label};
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
        mut remaining: Option<u32>,
        reach: Option<&mut Reach>,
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
        let mut seen = [
            BTreeMap::from([(start, start)]),
            BTreeMap::from([(goal, goal)]),
        ];
        let mut queues = [BTreeSet::from([(0, start)]), BTreeSet::from([(0, goal)])];
        let targets = [
            label::origin(self.key(goal.0)),
            label::origin(self.key(start.0)),
        ];
        let mut turn = 0_u32;
        while ground.available() && !queues[0].is_empty() && !queues[1].is_empty() {
            if let Some(left) = &mut remaining {
                if *left == 0 {
                    return Flood {
                        answer: None,
                        steps: turn,
                        read: Vec::new(),
                    };
                }
                *left -= 1;
            }
            let side = (turn % 2) as usize;
            turn += 1;
            let Some((_, node)) = queues[side].pop_first() else {
                break;
            };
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
