//! The shortest way from one part of the road network to the nearest other.
//!
//! The search runs from the town to be joined towards the network, and the
//! way is laid from the network towards the town. The price of a tile is its
//! walk from the town, which laying the other end does not change: the rest
//! of a half-laid way is the way a new search finds.
use super::super::placement::adjacent;
use super::survey::{Lookup, Nets, STEPS};
use super::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[cfg(test)]
#[path = "../../tests/economy/main_roads/search.rs"]
mod tests;

/// What a new tile of road costs: the length of the step to it.
const STRAIGHT: u32 = 5;
const DIAGONAL: u32 = 7;

pub(super) enum Outcome {
    /// Tiles to lay, from the network to the town.
    Way(Vec<TileCoord>),
    /// All ground around the town is searched and no road leads out of it.
    Closed,
}

struct Price {
    cost: u32,
    /// Distance to the nearest box. The boxes stay fixed for this search.
    ahead: u32,
}

pub(super) struct Search {
    player: PlayerId,
    /// The root of the net to be joined.
    pub(super) source: usize,
    /// The towns on that net.
    own: Vec<TileRect>,
    /// Where the search starts, taken up one a step.
    starts: Vec<(TileCoord, u32)>,
    /// Free tiles beside the other towns.
    beside: BTreeSet<TileCoord>,
    /// Boxes around the other nets and towns: no way is shorter than the
    /// distance to the nearest one.
    boxes: Vec<TileRect>,
    /// Roots of the nets that hold another town.
    reached: BTreeSet<usize>,
    /// Road that lies apart, by the root of its net, and the tile it was
    /// first met at: walking along it lays nothing.
    along: BTreeMap<usize, TileCoord>,
    best: Lookup<Price>,
    ground: Lookup<bool>,
    queue: BinaryHeap<Reverse<(u32, u32, TileCoord)>>,
    steps: u64,
}

fn length(dx: i32, dy: i32) -> u32 {
    if dx == 0 || dy == 0 {
        STRAIGHT
    } else {
        DIAGONAL
    }
}

/// The length of the straight way between a tile and the nearest in `rect`.
fn gap(tile: TileCoord, rect: TileRect) -> u32 {
    let dx = tile.x.abs_diff(tile.x.clamp(rect.min.x, rect.max.x - 1));
    let dy = tile.y.abs_diff(tile.y.clamp(rect.min.y, rect.max.y - 1));
    let diagonal = dx.min(dy);
    diagonal * DIAGONAL + (dx.max(dy) - diagonal) * STRAIGHT
}

fn bounds(tiles: &[TileCoord]) -> Option<TileRect> {
    let first = *tiles.first()?;
    let (mut min, mut max) = (first, first);
    for tile in tiles {
        min = TileCoord::new(min.x.min(tile.x), min.y.min(tile.y));
        max = TileCoord::new(max.x.max(tile.x), max.y.max(tile.y));
    }
    Some(TileRect::new(min, TileCoord::new(max.x + 1, max.y + 1)))
}

impl Search {
    pub(super) fn new(
        w: &GameWorld,
        refused: &BTreeSet<TileCoord>,
        player: PlayerId,
        nets: &Nets,
        source: usize,
        (own, others): (Vec<TileRect>, Vec<TileRect>),
    ) -> Self {
        let mut starts = Vec::new();
        let mut boxes = Vec::new();
        for (net, tiles) in nets.tiles.iter().enumerate() {
            if nets.root(net) == source {
                starts.extend(tiles.iter().map(|&tile| (tile, 0)));
            } else {
                boxes.extend(bounds(tiles));
            }
        }
        let mut beside = BTreeSet::new();
        for (towns, mine) in [(&own, true), (&others, false)] {
            for &town in towns {
                for tile in perimeter_tiles(town) {
                    if !w.road_fits(player, tile, refused) {
                        continue;
                    }
                    if mine {
                        starts.push((tile, STRAIGHT));
                    } else {
                        beside.insert(tile);
                    }
                }
            }
        }
        boxes.extend(others.iter().map(|town| {
            TileRect::new(
                TileCoord::new(town.min.x - 1, town.min.y - 1),
                TileCoord::new(town.max.x + 1, town.max.y + 1),
            )
        }));
        // The first nets are the towns', one each.
        let reached = (0..own.len() + others.len())
            .map(|town| nets.root(town))
            .filter(|&root| root != source)
            .collect();
        Self {
            player,
            source,
            own,
            starts,
            beside,
            boxes,
            reached,
            along: BTreeMap::new(),
            best: Lookup::default(),
            ground: Lookup::default(),
            queue: BinaryHeap::new(),
            steps: 0,
        }
    }

    pub(super) fn step(
        &mut self,
        w: &GameWorld,
        refused: &BTreeSet<TileCoord>,
        nets: &Nets,
    ) -> Option<Outcome> {
        self.steps += 1;
        if let Some((tile, cost)) = self.starts.pop() {
            self.reach(w, refused, None, tile, cost);
            return None;
        }
        let Some(Reverse((_, cost, tile))) = self.queue.pop() else {
            return Some(Outcome::Closed);
        };
        if self.best.get(&tile).is_none_or(|known| known.cost != cost) {
            return None;
        }
        let net = nets.at(tile).filter(|&net| net != self.source);
        if self.beside.contains(&tile) || net.is_some_and(|net| self.reached.contains(&net)) {
            return Some(self.trace(w, nets, tile));
        }
        if let Some(net) = net
            && !self.along.contains_key(&net)
        {
            self.along.insert(net, tile);
            for (part, tiles) in nets.tiles.iter().enumerate() {
                if nets.root(part) == net {
                    for &other in tiles {
                        self.reach(w, refused, None, other, cost);
                    }
                }
            }
        }
        for (dx, dy) in STEPS {
            let next = TileCoord::new(tile.x + dx, tile.y + dy);
            let total = cost + length(dx, dy);
            self.reach(w, refused, Some(tile), next, total);
        }
        None
    }

    /// Check the offer and store it with one lookup. Starts and tiles on
    /// a net just joined are reached without a step over new ground.
    fn reach(
        &mut self,
        w: &GameWorld,
        refused: &BTreeSet<TileCoord>,
        from: Option<TileCoord>,
        tile: TileCoord,
        cost: u32,
    ) {
        let entry = self.best.entry(tile);
        if let std::collections::hash_map::Entry::Occupied(known) = &entry
            && known.get().cost <= cost
        {
            return;
        }
        if let Some(from) = from {
            let player = self.player;
            let open = self
                .ground
                .entry(tile)
                .or_insert_with(|| match w.road_tile(player, tile) {
                    RoadTile::Vacant => w.can_pave(player, tile, refused),
                    other => other.stands(),
                });
            if !*open || !w.road_step(from, tile) {
                return;
            }
        }
        let price = entry.or_insert_with(|| Price {
            cost,
            ahead: self.boxes.iter().map(|&r| gap(tile, r)).min().unwrap_or(0),
        });
        price.cost = cost;
        self.queue.push(Reverse((cost + price.ahead, cost, tile)));
    }

    /// The tiles to lay from `end` on the network back to the town.
    fn trace(&self, w: &GameWorld, nets: &Nets, end: TileCoord) -> Outcome {
        let mut way = Vec::new();
        let mut at = end;
        loop {
            if !w.road_tile(self.player, at).stands() {
                way.push(at);
            }
            let net = nets.at(at);
            if net == Some(self.source) {
                break;
            }
            // Along a road that stands apart: on to where it was met.
            if let Some(&met) = net.and_then(|net| self.along.get(&net)) {
                at = met;
            }
            let cost = self.best[&at].cost;
            if cost == STRAIGHT && self.own.iter().any(|&town| adjacent(town, at)) {
                break;
            }
            let before = STEPS.iter().find_map(|&(dx, dy)| {
                let from = TileCoord::new(at.x + dx, at.y + dy);
                let known = self.best.get(&from)?.cost;
                (known + length(dx, dy) == cost && w.road_step(from, at)).then_some(from)
            });
            // The ground closed behind the search.
            let Some(before) = before else {
                return Outcome::Closed;
            };
            at = before;
        }
        if way.is_empty() {
            return Outcome::Closed;
        }
        Outcome::Way(way)
    }

    pub(super) fn hash(&self, h: &mut blake3::Hasher) {
        for n in [
            self.source as u64,
            self.steps,
            self.starts.len() as u64,
            self.best.len() as u64,
            self.ground.len() as u64,
            self.queue.len() as u64,
            self.along.len() as u64,
        ] {
            h.update(&n.to_le_bytes());
        }
        if let Some(Reverse((ahead, cost, tile))) = self.queue.peek() {
            h.update(&ahead.to_le_bytes());
            h.update(&cost.to_le_bytes());
            h.update(&tile.x.to_le_bytes());
            h.update(&tile.y.to_le_bytes());
        }
    }
}
