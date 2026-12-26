//! Which stretch of the road network a march should take: a shortest way
//! over the patches of `Roads`, then the exact tiles along that way.
use crate::game_world::economy::movement::road_cost;
use crate::game_world::economy::state::roads::{Network, PatchKey, Roads};
use aoe_core::TileCoord;
use aoe_map::{RoadWay, straight_cost};
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap};

/// Shorter trips gain too little to look for a road.
const SHORTEST_TILES: u64 = 8;

pub(super) struct RoadSearch<'a> {
    pub(super) roads: &'a Roads,
    pub(super) from: TileCoord,
    pub(super) to: TileCoord,
    /// Whether a walker can step between two neighbouring tiles.
    pub(super) clear: &'a dyn Fn(TileCoord, TileCoord) -> bool,
}

/// Whether a road tile in the square at `corner` could lie on a way from
/// `from` to `to` that costs less than `walk`.
fn within(from: TileCoord, to: TileCoord, walk: u64, corner: TileCoord, side: i32) -> bool {
    let nearest = |tile: TileCoord| {
        TileCoord::new(
            tile.x.clamp(corner.x, corner.x + side - 1),
            tile.y.clamp(corner.y, corner.y + side - 1),
        )
    };
    straight_cost(from, nearest(from)) + road_cost(straight_cost(nearest(to), to)) < walk
}

/// How much longer than the straight line a march counts its way round
/// water or a wood when it asks whether a road is near.
pub(super) const DETOUR: u64 = 2;

/// Whether a march from `from` to `to` finds `roads_near` through the area
/// of the road tile `road`.
pub(super) fn near_enough(road: TileCoord, from: TileCoord, to: TileCoord) -> bool {
    let (corner, side) = Roads::area_around(road);
    within(from, to, DETOUR * straight_cost(from, to), corner, side)
}

/// Whether a road could save time on a way of `detour` times the straight one.
pub(super) fn roads_near(roads: &Roads, from: TileCoord, to: TileCoord, detour: u64) -> bool {
    let walk = straight_cost(from, to);
    !roads.is_empty()
        && walk >= SHORTEST_TILES * u64::from(aoe_map::ORTHOGONAL_COST)
        && roads.any_area(from, detour * walk, |corner, side| {
            within(from, to, detour * walk, corner, side)
        })
}

impl RoadSearch<'_> {
    /// The way, and the work of looking for it: patches and tiles visited.
    pub(super) fn way(&self, walk: u64) -> (Option<RoadWay>, u32) {
        let mut work = 0;
        (self.look(walk, &mut work), work)
    }

    fn look(&self, walk: u64, work: &mut u32) -> Option<RoadWay> {
        // Pairs of patches whose road is closed to this walker (a gate, a
        // wall across it): each failed attempt closes one more pair.
        let mut closed = BTreeSet::new();
        loop {
            let chain = self.chain(walk, &closed, work)?;
            match self.tiles(&chain, work) {
                Ok((cost, tiles)) => {
                    return (tiles.len() > 1).then(|| RoadWay {
                        turns: turns(&tiles),
                        cost,
                    });
                }
                Err(reached) => {
                    let pair = (*chain.get(reached)?, *chain.get(reached + 1)?);
                    closed.insert(pair);
                    closed.insert((pair.1, pair.0));
                }
            }
        }
    }

    /// Price disconnected roads separately. All patch links stay inside
    /// one network. Even on a perfect road both ends outside its bounds
    /// have to be walked at ordinary speed.
    fn chain(
        &self,
        walk: u64,
        closed: &BTreeSet<(PatchKey, PatchKey)>,
        work: &mut u32,
    ) -> Option<Vec<PatchKey>> {
        let networks = self.roads.networks();
        let direct = straight_cost(self.from, self.to);
        // A seed must pay for its approach and at least the straight
        // remaining distance at road speed. Skip entire areas that lose
        // that comparison, without restricting any later expansion.
        let local = self.roads.local_starts(self.from, walk, |corner, side| {
            within(self.from, self.to, walk, corner, side)
        });
        let mut candidates = Vec::new();
        let mut consider = |key, network: &Network| {
            let leave = network.distance(self.to);
            let off = network.distance(self.from) + leave;
            // Triangle inequality: at least `direct` in total, at least
            // `off` of it on foot. All step lengths are multiples of eight,
            // so road_cost is additive over every link of the chain.
            let bound = off + road_cost(direct.saturating_sub(off));
            if bound < walk {
                // The seed used for storage may vary with edit order. The
                // least occupied cell breaks every tie before that seed.
                candidates.push(Reverse((bound, network.first, key, leave)));
            }
        };
        if let Some(starts) = &local {
            for &key in starts.keys() {
                consider(key, &networks[&key]);
            }
        } else {
            for (&key, network) in networks {
                consider(key, network);
            }
        }
        let mut candidates = BinaryHeap::from(candidates);
        let mut best = aoe_map::FastMap::<PatchKey, (u64, Option<PatchKey>)>::default();
        let mut queue = BinaryHeap::new();
        // Keep the original heap tie order even across independent roads.
        let mut found: Option<(u64, u64, u64, PatchKey)> = None;
        let mut limit = walk;
        while let Some(Reverse((lower, _, network, leave))) = candidates.pop() {
            if lower >= limit {
                break;
            }
            // Every possible exit still costs at least this much more
            // than going all the way to the goal at road speed.
            let extra = leave - road_cost(leave);
            let ahead = |at| road_cost(straight_cost(at, self.to));
            queue.clear();
            let cells = match &local {
                Some(starts) => &starts[&network],
                None => &networks[&network].cells,
            };
            for &cell in cells {
                for (n, patch) in (0u8..).zip(self.roads.patches(cell)) {
                    let cost = straight_cost(self.from, patch.at);
                    let bound = cost + ahead(patch.at);
                    if bound + extra < limit {
                        best.insert((cell, n), (cost, None));
                        queue.push(Reverse((bound, cost, (cell, n))));
                    }
                }
            }
            while let Some(Reverse((bound, cost, key))) = queue.pop() {
                if bound + extra >= limit {
                    break;
                }
                if best.get(&key).is_none_or(|&(known, _)| known != cost) {
                    continue;
                }
                *work += 1;
                let patch = self.roads.patches(key.0).get(usize::from(key.1))?;
                let total = cost + straight_cost(patch.at, self.to);
                let candidate = (total, bound, cost, key);
                if total < limit && found.is_none_or(|old| candidate < old) {
                    found = Some(candidate);
                    // Equal-cost exits in another network may win a tie.
                    limit = total + 1;
                }
                for &(next, length) in &patch.links {
                    if closed.contains(&(key, next)) {
                        continue;
                    }
                    let cost = cost + road_cost(u64::from(length));
                    if best.get(&next).is_none_or(|&(known, _)| cost < known) {
                        let there = self.roads.patches(next.0);
                        let at = there.get(usize::from(next.1))?.at;
                        let bound = cost + ahead(at);
                        if bound + extra < limit {
                            best.insert(next, (cost, Some(key)));
                            queue.push(Reverse((bound, cost, next)));
                        }
                    }
                }
            }
        }
        let mut chain = vec![found?.3];
        while let Some(&(_, Some(before))) = chain.last().and_then(|key| best.get(key)) {
            chain.push(before);
        }
        chain.reverse();
        Some(chain)
    }

    /// The best road tiles through the patches of `chain`, with the tile to
    /// join and the tile to leave at; or how far along it the road is open.
    fn tiles(&self, chain: &[PatchKey], work: &mut u32) -> Result<(u64, Vec<TileCoord>), usize> {
        // The queue breaks ties by tile. This table is only ever looked
        // up by coordinate, with the chain index, cost and parent together.
        let mut place = aoe_map::FastMap::default();
        let mut queue = BinaryHeap::new();
        for (i, &(cell, patch)) in chain.iter().enumerate() {
            let patches = self.roads.patches(cell);
            for &tile in patches
                .get(usize::from(patch))
                .map_or(&[][..], |p| &p.tiles)
            {
                let cost = if i < 2 {
                    let cost = straight_cost(self.from, tile);
                    queue.push(Reverse((cost, tile)));
                    cost
                } else {
                    u64::MAX
                };
                place.insert(tile, (i, cost, tile));
            }
        }
        let (mut reached, mut found) = (0, None::<(u64, TileCoord)>);
        while let Some(Reverse((cost, at))) = queue.pop() {
            let (i, known, _) = place[&at];
            if known != cost {
                continue;
            }
            *work += 1;
            reached = reached.max(i);
            if i + 2 >= chain.len() {
                let total = cost + straight_cost(at, self.to);
                if found.is_none_or(|(known, _)| total < known) {
                    found = Some((total, at));
                }
            }
            for (dx, dy) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))) {
                let next = TileCoord::new(at.x + dx, at.y + dy);
                let Some((_, known, parent)) = place.get_mut(&next) else {
                    continue;
                };
                let cost = cost + road_cost(straight_cost(at, next));
                if cost < *known && (self.clear)(at, next) {
                    *known = cost;
                    *parent = at;
                    queue.push(Reverse((cost, next)));
                }
            }
        }
        // Reaching the last patch but one is not yet crossing the chain.
        if reached + 1 < chain.len() {
            return Err(reached);
        }
        let Some((_, last)) = found else {
            return Err(reached);
        };
        let mut tiles = vec![last];
        let mut at = last;
        while place[&at].2 != at {
            at = place[&at].2;
            tiles.push(at);
        }
        tiles.reverse();
        let cost = place[&last].1 - straight_cost(self.from, at);
        Ok((cost, tiles))
    }
}

/// The first tile, every tile where the direction changes, and the last.
fn turns(tiles: &[TileCoord]) -> Vec<TileCoord> {
    let mut turns = Vec::new();
    for (i, &tile) in tiles.iter().enumerate() {
        let straight = i > 0
            && tiles.get(i + 1).is_some_and(|next| {
                let before = tiles[i - 1];
                (next.x - tile.x, next.y - tile.y) == (tile.x - before.x, tile.y - before.y)
            });
        if !straight {
            turns.push(tile);
        }
    }
    turns
}

#[path = "roads/tests.rs"]
#[cfg(test)]
mod tests;
