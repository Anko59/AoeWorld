//! Distant claims scattered among a realm's seats. Resolve the common
//! case of a local winner backwards from the goal. Long walks still use
//! the shared directed search with all sources in play.
use super::{ANY_PLAYER, CHUNK, Node, RegionGround, Regions, region_cost};
use aoe_core::TileCoord;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

type Claim = (u32, u32);

impl Regions {
    /// Same costs and tie breakers as [Self::nearest_regions]. Avoid a
    /// single destination box spanning widely separated groups of targets.
    pub fn nearest_scattered(
        &mut self,
        ground: &dyn RegionGround,
        sources: &[(TileCoord, u32, u32)],
        targets: &[TileCoord],
    ) -> BTreeMap<TileCoord, Claim> {
        let mut starts = BTreeMap::new();
        for &(tile, cost, id) in sources {
            if let Some(node) = self.local_ground(ground, tile) {
                let claim = (cost, id, tile);
                let best = starts.entry(node).or_insert(claim);
                *best = (*best).min(claim);
            }
        }
        let mut goals = BTreeMap::<_, Vec<_>>::new();
        for &tile in targets {
            if let Some(node) = self.local_ground(ground, tile) {
                goals.entry(node).or_default().push(tile);
            }
        }
        // Preserve the forward corridor for groups far from every seat.
        let mut nearby = BTreeSet::new();
        for &(chunk, _) in starts.keys() {
            let (x, y) = self.key(chunk);
            for cy in y - 2..=y + 2 {
                for cx in x - 2..=x + 2 {
                    nearby.insert((cx, cy));
                }
            }
        }
        let mut result = BTreeMap::new();
        let mut remaining = BTreeMap::<_, Vec<_>>::new();
        for (goal, tiles) in goals {
            if nearby.contains(&self.key(goal.0))
                && let Some(claim) = self.local_winner(ground, &starts, goal)
            {
                result.extend(tiles.into_iter().map(|t| (t, claim)));
            } else {
                let (x, y) = self.key(goal.0);
                remaining.entry((x / 3, y / 3)).or_default().extend(tiles);
            }
        }
        let exits: Vec<_> = starts
            .values()
            .map(|&(cost, id, tile)| (tile, cost, id))
            .collect();
        for tiles in remaining.values() {
            result.extend(self.nearest_regions(ground, &exits, tiles));
        }
        result
    }

    /// The first unsettled distance bounds every unseen source because
    /// seed costs are nonnegative. At equality another id could still win.
    /// If this quick proof fails the caller resolves the whole group.
    fn local_winner(
        &mut self,
        ground: &dyn RegionGround,
        starts: &BTreeMap<Node, (u32, u32, TileCoord)>,
        goal: Node,
    ) -> Option<Claim> {
        let mut queue = BinaryHeap::from([Reverse((0u32, goal))]);
        let mut best = BTreeMap::from([(goal, 0)]);
        let mut winner: Option<Claim> = None;
        while let Some(Reverse((cost, node))) = queue.pop() {
            if winner.is_some_and(|(score, _)| score < cost) {
                break;
            }
            if best[&node] != cost {
                continue;
            }
            if let Some(&(initial, id, _)) = starts.get(&node) {
                let claim = (cost + initial, id);
                winner = Some(winner.map_or(claim, |old| old.min(claim)));
            }
            // Even the first step to another chunk costs at least this.
            if cost == 0
                && winner.is_some_and(|(score, _)| score < 5 * CHUNK as u32)
                && starts
                    .range((node.0, 0)..=(node.0, u16::MAX))
                    .nth(1)
                    .is_none()
            {
                return winner;
            }
            if best.len() > 32 {
                return None;
            }
            let from = self.key(node.0);
            for prev in self.adjacent(ground, ANY_PLAYER, node, node, true) {
                let next = cost + region_cost(self.key(prev.0), from).max(1);
                if winner.is_some_and(|(score, _)| score < next)
                    || best.get(&prev).is_some_and(|&old| old <= next)
                {
                    continue;
                }
                best.insert(prev, next);
                queue.push(Reverse((next, prev)));
            }
        }
        winner
    }
}
