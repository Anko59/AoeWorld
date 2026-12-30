//! Many reachability questions that share an origin or a destination. The
//! answers are exactly `Regions::reachable`'s; only the reachable closure,
//! which visits every gated link, is built once per start region instead of
//! once per question.
use super::*;

use super::flood::Node;
mod nearest;
use aoe_core::TileRect;

/// Local pieces of ground around one footprint. Only geometry is shared:
/// gate access, the nearest tile and reachability depend on the caller.
#[derive(Debug)]
pub(super) struct Border {
    rect: TileRect,
    witness: witness::Witness,
    tiles: Vec<(Node, TileCoord)>,
}

impl Regions {
    fn read_border(&mut self, ground: &dyn RegionGround, rect: TileRect) -> Box<Border> {
        let mut chunks = Vec::new();
        let mut tiles = Vec::new();
        for tile in rect.border_tiles() {
            if let Some(chunk) = self.chunk_of(tile)
                && !chunks.contains(&chunk)
            {
                // A blocked door may open, even on an entirely closed side.
                chunks.push(chunk);
            }
            if let Some(node) = self.lazy_node(ground, tile) {
                tiles.push((node, tile));
            }
        }
        tiles.sort_unstable_by_key(|&(node, _)| node);
        Box::new(Border {
            rect,
            witness: self.proofs.stamps.witness(chunks),
            tiles,
        })
    }

    /// A walk to the outermost tiles of a rectangle. Ask the nearest tile
    /// on each distinct piece of ground. That endpoint matters: a straight
    /// ray can settle an otherwise inconclusive bounded search.
    pub fn reachable_border_bounded(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        rect: TileRect,
        limit: u32,
    ) -> RegionReachability {
        use std::hash::{Hash, Hasher};
        let mut hash = TileHasher::default();
        rect.min.hash(&mut hash);
        if self.borders.is_empty() {
            self.borders.resize_with(4096, || None);
        }
        let slot = hash.finish() as usize % self.borders.len();
        let border = self.borders[slot]
            .take()
            .and_then(|mut b| {
                (b.rect == rect && self.proofs.stamps.hold(&mut b.witness).is_some()).then_some(b)
            })
            .unwrap_or_else(|| self.read_border(ground, rect));
        let groups = border.tiles.chunk_by(|a, b| a.0 == b.0);
        let mut way = RegionReachability::Unreachable;
        for group in groups {
            let Some(&(goal, first)) = group.first() else {
                continue;
            };
            let nearest = || {
                group
                    .iter()
                    .map(|&(_, tile)| tile)
                    .min_by_key(|tile| {
                        let (dx, dy) = (tile.x.abs_diff(from.x), tile.y.abs_diff(from.y));
                        (dx.max(dy), dx.min(dy), tile.y, tile.x)
                    })
                    .unwrap_or(first)
            };
            match self.contact_way(ground, player, from, goal, nearest, limit) {
                RegionReachability::Unreachable => {}
                RegionReachability::Unknown => way = RegionReachability::Unknown,
                _ => {
                    way = RegionReachability::Connected;
                    break;
                }
            }
        }
        if ground.available() {
            self.borders[slot] = Some(border);
        }
        way
    }

    /// As above for work spots in caller preference order.
    pub fn reachable_contacts_bounded(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        contacts: impl Iterator<Item = TileCoord>,
        limit: u32,
    ) -> RegionReachability {
        use RegionReachability::{Connected, Unknown, Unreachable};
        let mut result = Unreachable;
        let mut first = None;
        let mut rest = Vec::new();
        for tile in contacts {
            let Some(goal) = self.lazy_node(ground, tile) else {
                continue;
            };
            if Some(goal) == first || rest.contains(&goal) {
                continue;
            }
            if first.is_none() {
                first = Some(goal);
            } else {
                rest.push(goal);
            }
            match self.contact_way(ground, player, from, goal, || tile, limit) {
                Unknown => result = Unknown,
                Unreachable => {}
                _ => return Connected,
            }
        }
        result
    }

    /// Only connectivity matters. A current flood within budget suffices
    /// without testing a ray. Other rays and exhausted searches do not.
    fn contact_way(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        goal: Node,
        tile: impl FnOnce() -> TileCoord,
        limit: u32,
    ) -> RegionReachability {
        use RegionReachability::{Connected, Unknown, Unreachable};
        if limit == 0 {
            return Unknown;
        }
        if let Some(start) = self.current_lazy_node(from) {
            if start == goal && self.allowed_node(player, start, start) {
                return Connected;
            }
            if let Some((yes, steps)) = self.proofs.get_steps(proofs::Query(player, start, goal))
                && steps != u32::MAX
                && steps <= limit
            {
                return if yes { Connected } else { Unreachable };
            }
        }
        self.reachable_bounded(ground, player, from, tile(), limit)
    }

    /// `reachable` from one origin to each of `to`, with the same answers.
    /// The origin's reachable closure, which visits every gated link, is
    /// built once rather than once per goal.
    pub fn reachable_each(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: TileCoord,
        to: &[TileCoord],
    ) -> Vec<bool> {
        if self.chunks.is_empty() {
            return to
                .iter()
                .map(|&tile| self.reachable(ground, player, from, tile))
                .collect();
        }
        self.flush(ground);
        let roots = self.reachable_roots(player, from);
        to.iter()
            .map(|&tile| {
                self.node(tile).is_some_and(|goal| {
                    let goal = self.global.root(goal);
                    roots.contains(&self.closure_root(player, goal))
                })
            })
            .collect()
    }

    /// Whether every one of `from` reaches `to`, as `reachable` answers
    /// each; it stops at the first that does not. Starts in one region share
    /// one closure: it depends only on the start's region and its gate.
    pub fn reachable_from_all(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: &[TileCoord],
        to: TileCoord,
    ) -> bool {
        if self.chunks.is_empty() {
            return from
                .iter()
                .all(|&tile| self.reachable(ground, player, tile, to));
        }
        self.flush(ground);
        let Some(goal) = self.node(to) else {
            return from.is_empty();
        };
        let goal = self.closure_root(player, self.global.root(goal));
        let mut reached = BTreeSet::<(u32, u16)>::new();
        for &tile in from {
            let Some(region) = self.region_at(tile) else {
                return false;
            };
            if reached.contains(&region) {
                continue;
            }
            if !self.reachable_roots(player, tile).contains(&goal) {
                return false;
            }
            reached.insert(region);
        }
        true
    }

    /// `reachable` from each of `from` to one destination, with the same
    /// answers. Starts in one region share one closure: it depends only on
    /// the start's region and its gate.
    pub fn reachable_from_each(
        &mut self,
        ground: &dyn RegionGround,
        player: u32,
        from: &[TileCoord],
        to: TileCoord,
    ) -> Vec<bool> {
        if self.chunks.is_empty() {
            return from
                .iter()
                .map(|&tile| self.reachable(ground, player, tile, to))
                .collect();
        }
        self.flush(ground);
        let Some(goal) = self.node(to) else {
            return vec![false; from.len()];
        };
        let goal = self.closure_root(player, self.global.root(goal));
        let mut known = BTreeMap::<(u32, u16), bool>::new();
        from.iter()
            .map(|&tile| {
                let Some(region) = self.region_at(tile) else {
                    return false;
                };
                *known
                    .entry(region)
                    .or_insert_with(|| self.reachable_roots(player, tile).contains(&goal))
            })
            .collect()
    }
}

impl Regions {
    /// Nearest source on the directed graph of local regions. The caller
    /// supplies ground with gates already resolved for one player. Each
    /// source is (exit, initial cost, tie breaker). A region crossing costs
    /// five per tile between chunk centres, seven diagonally, and one for
    /// a one-way link within a chunk. This measures regional distance, not
    /// the length of a tile path inside each region.
    pub fn nearest_regions(
        &mut self,
        ground: &dyn RegionGround,
        sources: &[(TileCoord, u32, u32)],
        targets: &[TileCoord],
    ) -> BTreeMap<TileCoord, (u32, u32)> {
        use std::cmp::Reverse;
        use std::collections::BinaryHeap;

        let mut starts = BTreeMap::new();
        for &(tile, cost, id) in sources {
            if let Some(node) = self.local_ground(ground, tile) {
                let entry = starts.entry(node).or_insert((cost, id, tile));
                *entry = (*entry).min((cost, id, tile));
            }
        }
        let mut goals = BTreeMap::<_, Vec<_>>::new();
        for &tile in targets {
            if let Some(node) = self.local_ground(ground, tile) {
                goals.entry(node).or_default().push(tile);
            }
        }
        // One representative suffices: every tile of a local region is
        // mutually reachable. Prepared lands account for live bridges.
        goals.retain(|_, tiles| {
            starts
                .values()
                .any(|&(_, _, at)| !ground.apart(at, tiles[0]))
        });
        starts.retain(|_, &mut (_, _, at)| goals.values().any(|tiles| !ground.apart(at, tiles[0])));
        let mut result = BTreeMap::new();
        if goals.is_empty() {
            return result;
        }
        // Distance to the box containing all goals is a consistent lower
        // bound. For one distant cluster, avoid flooding behind the seats.
        let mut lo = (i32::MAX, i32::MAX);
        let mut hi = (0, 0);
        for &(chunk, _) in goals.keys() {
            let (x, y) = self.key(chunk);
            lo = (lo.0.min(x), lo.1.min(y));
            hi = (hi.0.max(x), hi.1.max(y));
        }
        let estimate =
            |(x, y): (i32, i32)| region_cost((x, y), (x.clamp(lo.0, hi.0), y.clamp(lo.1, hi.1)));
        let mut queue = BinaryHeap::new();
        let mut best = BTreeMap::new();
        for (node, (cost, id, _)) in starts {
            best.insert(node, (cost, id));
            queue.push(Reverse((
                cost + estimate(self.key(node.0)),
                id,
                Reverse(cost),
                node,
            )));
        }
        let mut probe = Pocket::default();
        while let Some(Reverse((_, id, Reverse(cost), node))) = queue.pop() {
            if best[&node] != (cost, id) {
                continue;
            }
            if let Some(tiles) = goals.remove(&node) {
                result.extend(tiles.into_iter().map(|tile| (tile, (cost, id))));
            }
            // Spend at most one reverse expansion per forward expansion.
            // A small enclosure runs dry before we flood its surroundings.
            let Some((&goal, _)) = goals.first_key_value() else {
                break;
            };
            if probe.sealed(self, ground, goal, node, &best) {
                for unreachable in &probe.seen {
                    goals.remove(unreachable);
                }
                if goals.is_empty() {
                    break;
                }
            }
            let from = self.key(node.0);
            for next in self.adjacent(ground, ANY_PLAYER, node, node, false) {
                let to = self.key(next.0);
                let candidate = cost + region_cost(from, to).max(1);
                if best.get(&next).is_some_and(|&old| old <= (candidate, id)) {
                    continue;
                }
                best.insert(next, (candidate, id));
                queue.push(Reverse((
                    candidate + estimate(to),
                    id,
                    Reverse(candidate),
                    next,
                )));
            }
        }
        result
    }
}

fn region_cost(a: (i32, i32), b: (i32, i32)) -> u32 {
    let (x, y) = (a.0.abs_diff(b.0), a.1.abs_diff(b.1));
    (7 * x.min(y) + 5 * x.abs_diff(y)) * CHUNK as u32
}

/// Live walls can cut off several chunks of the same prepared land.
/// Probe one unanswered region at a time. Meeting any forward discovery
/// proves reachability, but only the forward queue decides its winner.
#[derive(Default)]
struct Pocket {
    goal: Option<flood::Node>,
    open: BTreeSet<(u32, flood::Node)>,
    seen: BTreeSet<flood::Node>,
}

impl Pocket {
    fn sealed(
        &mut self,
        regions: &mut Regions,
        ground: &dyn RegionGround,
        goal: flood::Node,
        front: flood::Node,
        reached: &BTreeMap<flood::Node, (u32, u32)>,
    ) -> bool {
        if self.goal != Some(goal) {
            self.goal = Some(goal);
            self.open.clear();
            self.seen.clear();
            self.open.insert((0, goal));
            self.seen.insert(goal);
        }
        let Some((_, node)) = self.open.pop_first() else {
            // Already met the forward search. Wait for its shortest path.
            return false;
        };
        if reached.contains_key(&node) {
            self.open.clear();
            return false;
        }
        for prev in regions.adjacent(ground, ANY_PLAYER, node, node, true) {
            if self.seen.insert(prev) {
                let toward = region_cost(regions.key(prev.0), regions.key(front.0));
                self.open.insert((toward, prev));
            }
        }
        self.open.is_empty()
    }
}
