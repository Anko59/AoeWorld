//! One search outward from a destination, shared by every walk to it. It goes
//! backwards over the directed region steps, so cliffs and a player's gates
//! count as they do for a walker, and it goes on only as far as the walkers
//! asked about need. Each walk is then priced forwards along the regions the
//! search chose; walks that meet share the rest of the way.
use super::{Node, RegionGround, Regions, TileCoord, label};
use crate::navigation::heuristic;
use crate::navigation::regions::{CELLS, CHUNK};
use std::collections::{BTreeMap, BTreeSet};

/// A priced walk. `points` runs from the first tile to the last; every step
/// of the walk lies on a straight segment between two consecutive points.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct March {
    pub cost: u64,
    pub points: Vec<TileCoord>,
}

/// How the search reached a region: its cost to the destination from the tile
/// the region is left by, and the region entered there.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Step {
    cost: u64,
    at: TileCoord,
    next: Node,
}

/// The way on from one tile of a region.
#[derive(Clone, Debug, Eq, PartialEq)]
struct Tail {
    cost: u64,
    exit: TileCoord,
    turns: Vec<TileCoord>,
    onward: Option<(Node, TileCoord)>,
}

/// A search toward one destination, good while the ground does not change.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Spread {
    player: u32,
    to: TileCoord,
    /// The box the walkers are in: the search leans that way. It steers the
    /// order of the search only, not what a walk costs.
    around: (TileCoord, TileCoord),
    goal: Option<Node>,
    open: BTreeSet<(u64, Node)>,
    reached: BTreeMap<Node, Step>,
    settled: BTreeSet<Node>,
    tails: BTreeMap<(Node, TileCoord), Tail>,
}

impl Spread {
    pub fn new(player: u32, to: TileCoord, around: (TileCoord, TileCoord)) -> Self {
        Self {
            player,
            to,
            around,
            goal: None,
            open: BTreeSet::new(),
            reached: BTreeMap::new(),
            settled: BTreeSet::new(),
            tails: BTreeMap::new(),
        }
    }

    /// At least what is left from `at` to any walker.
    fn rest(&self, at: TileCoord) -> u64 {
        let (min, max) = self.around;
        let near = TileCoord::new(
            at.x.clamp(min.x, max.x.max(min.x)),
            at.y.clamp(min.y, max.y.max(min.y)),
        );
        heuristic(at, near)
    }
}

impl Regions {
    /// The walk from the first of `froms` that has one, and which that is.
    pub fn march(
        &mut self,
        ground: &dyn RegionGround,
        spread: &mut Spread,
        froms: &[TileCoord],
    ) -> Option<(usize, March)> {
        let (player, to) = (spread.player, spread.to);
        let first = *froms.first()?;
        if self.clear_ray(ground, player, first, to) {
            return Some((0, straight(first, to)));
        }
        let goal = self.lazy_node(ground, to)?;
        if spread.goal.is_none() {
            spread.goal = Some(goal);
            let step = Step {
                cost: 0,
                at: to,
                next: goal,
            };
            spread.reached.insert(goal, step);
            spread.open.insert((spread.rest(to), goal));
        }
        let nodes: Vec<_> = froms
            .iter()
            .map(|&from| {
                self.lazy_node(ground, from).filter(|&node| {
                    self.allowed_node(player, node, node) && self.allowed_node(player, goal, node)
                })
            })
            .collect();
        let mut at = self.spread_to(ground, spread, &nodes)?;
        // An earlier tile may lie on ground the search has not come to yet.
        for earlier in 0..at {
            let node = nodes[earlier];
            if node.is_some()
                && node != nodes[at]
                && self.reachable(ground, player, froms[earlier], to)
            {
                at = earlier + self.spread_to(ground, spread, &nodes[earlier..=earlier])?;
                break;
            }
        }
        let (from, node) = (froms[at], nodes[at]?);
        if self.clear_ray(ground, player, from, to) {
            return Some((at, straight(from, to)));
        }
        Some((at, self.walk_along(ground, spread, node, from)?))
    }

    /// Spreads until one of `nodes` is settled; the first of them that is.
    fn spread_to(
        &mut self,
        ground: &dyn RegionGround,
        spread: &mut Spread,
        nodes: &[Option<Node>],
    ) -> Option<usize> {
        let (player, goal) = (spread.player, spread.goal?);
        loop {
            let settled = |node: &Option<Node>| node.is_some_and(|n| spread.settled.contains(&n));
            if let Some(at) = nodes.iter().position(settled) {
                return Some(at);
            }
            if !ground.available() {
                return None;
            }
            let (_, node) = spread.open.pop_first()?;
            spread.settled.insert(node);
            self.load(ground, node.0);
            let Step { cost, at, .. } = spread.reached[&node];
            for back in self.adjacent(ground, player, node, goal, true) {
                if spread.settled.contains(&back) {
                    continue;
                }
                self.load(ground, back.0);
                let origin = label::origin(self.key(back.0));
                let middle = TileCoord::new(origin.x + CHUNK / 2, origin.y + CHUNK / 2);
                let Some((exit, entry)) = self.crossing(back, node, middle, at, true) else {
                    continue;
                };
                let Some(inside) = self.stretch(ground, player, node, (entry, at), None) else {
                    continue;
                };
                let total = cost + heuristic(exit, entry) + inside;
                if let Some(known) = spread.reached.get(&back) {
                    if known.cost <= total {
                        continue;
                    }
                    let key = (known.cost + spread.rest(known.at), back);
                    spread.open.remove(&key);
                }
                let step = Step {
                    cost: total,
                    at: exit,
                    next: node,
                };
                spread.reached.insert(back, step);
                spread.open.insert((total + spread.rest(exit), back));
            }
        }
    }

    /// Prices the walk from `from` forwards through the regions the search
    /// chose, choosing each crossing from where the walker then stands.
    fn walk_along(
        &mut self,
        ground: &dyn RegionGround,
        spread: &mut Spread,
        start: Node,
        from: TileCoord,
    ) -> Option<March> {
        let (player, to, goal) = (spread.player, spread.to, spread.goal?);
        let (mut node, mut at) = (start, from);
        let mut unpriced = Vec::new();
        while !spread.tails.contains_key(&(node, at)) {
            self.load(ground, node.0);
            let mut turns = Vec::new();
            if node == goal {
                let cost = self.stretch(ground, player, node, (at, to), Some(&mut turns))?;
                let tail = Tail {
                    cost,
                    exit: to,
                    turns,
                    onward: None,
                };
                spread.tails.insert((node, at), tail);
                break;
            }
            let next = spread.reached.get(&node)?.next;
            self.load(ground, next.0);
            let (exit, entry) = self.crossing(node, next, at, to, true)?;
            let cost = self.stretch(ground, player, node, (at, exit), Some(&mut turns))?;
            let tail = Tail {
                cost: cost + heuristic(exit, entry),
                exit,
                turns,
                onward: Some((next, entry)),
            };
            unpriced.push(((node, at), tail));
            (node, at) = (next, entry);
        }
        for (key, mut tail) in unpriced.into_iter().rev() {
            tail.cost += spread.tails.get(&tail.onward?)?.cost;
            spread.tails.insert(key, tail);
        }
        let cost = spread.tails.get(&(start, from))?.cost;
        let mut points = Vec::new();
        let mut next = Some((start, from));
        while let Some(key) = next {
            let tail = spread.tails.get(&key)?;
            points.push(key.1);
            points.extend_from_slice(&tail.turns);
            points.push(tail.exit);
            next = tail.onward;
        }
        points.dedup();
        Some(March { cost, points })
    }

    /// The walk inside one region; `turns` receives where it turns.
    fn stretch(
        &self,
        ground: &dyn RegionGround,
        player: u32,
        node: Node,
        (from, to): (TileCoord, TileCoord),
        turns: Option<&mut Vec<TileCoord>>,
    ) -> Option<u64> {
        if self.clear_ray(ground, player, from, to) {
            Some(heuristic(from, to))
        } else {
            self.label_walk(node, from, to, turns)
        }
    }

    /// Only a blocked segment within one 32 by 32 chunk needs tile A*.
    fn label_walk(
        &self,
        (chunk, region): Node,
        from: TileCoord,
        to: TileCoord,
        turns: Option<&mut Vec<TileCoord>>,
    ) -> Option<u64> {
        let origin = label::origin(self.key(chunk));
        let tile_at = |cell: usize| {
            TileCoord::new(
                origin.x + cell as i32 % CHUNK,
                origin.y + cell as i32 / CHUNK,
            )
        };
        let raster = &self.pending[&chunk];
        let (start, goal) = (label::index(from), label::index(to));
        let mut costs = [u64::MAX; CELLS];
        let mut parents = [0_u16; CELLS];
        costs[start] = 0;
        let mut open = BTreeSet::from([(heuristic(from, to), start)]);
        while let Some((_, cell)) = open.pop_first() {
            if cell == goal {
                if let Some(turns) = turns {
                    let offset = turns.len();
                    let mut at = cell;
                    let mut onward = None;
                    while at != start {
                        let back = usize::from(parents[at]);
                        let (here, before) = (tile_at(at), tile_at(back));
                        let step = (here.x - before.x, here.y - before.y);
                        if onward.is_some_and(|next| next != step) {
                            turns.push(here);
                        }
                        onward = Some(step);
                        at = back;
                    }
                    turns[offset..].reverse();
                }
                return Some(costs[cell]);
            }
            let at = tile_at(cell);
            for direction in 0..8 {
                let Some(next) = label::neighbour(cell, direction) else {
                    continue;
                };
                if raster.labels.at(next) != region
                    || !raster.steps.at(cell).allows(direction, self.bucket)
                {
                    continue;
                }
                let tile = tile_at(next);
                let cost = costs[cell] + heuristic(at, tile);
                if costs[next] <= cost {
                    continue;
                }
                let rest = heuristic(tile, to);
                if costs[next] != u64::MAX {
                    open.remove(&(costs[next] + rest, next));
                }
                costs[next] = cost;
                parents[next] = cell as u16;
                open.insert((cost + rest, next));
            }
        }
        None
    }
}

fn straight(from: TileCoord, to: TileCoord) -> March {
    March {
        cost: heuristic(from, to),
        points: vec![from, to],
    }
}
