//! March on clear ground, or take an entrance from the shared component
//! corridor. Only the next chunk needs a tile walk, never an expanding
//! whole-map tile frontier. Every emitted step reads the player's own ground.
use super::super::hierarchy::Look;
use super::{RoutePlanner, RouteTerrain, Terminal, heuristic, search};
use crate::{CHUNK_TILES, MapChunkGenerator, PortalAnswers, ResourceOverlay};
use aoe_core::TileCoord;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

#[path = "march/roads.rs"]
mod roads;
#[path = "march/tests.rs"]
#[cfg(test)]
mod tests;
pub(super) use roads::RoadAnswer;
pub use roads::RoadWay;

type Graph<'a> = (&'a PortalAnswers, u64, &'a MapChunkGenerator);
const CELLS: usize = (CHUNK_TILES * CHUNK_TILES) as usize;
const UNSEEN: u8 = u8::MAX;

struct March<'a> {
    terrain: &'a dyn RouteTerrain,
    overlay: &'a ResourceOverlay,
    cancelled: &'a dyn Fn() -> bool,
}

fn index(tile: TileCoord) -> usize {
    (tile.x.rem_euclid(CHUNK_TILES) + CHUNK_TILES * tile.y.rem_euclid(CHUNK_TILES)) as usize
}

fn chunk(tile: TileCoord) -> (i32, i32) {
    (
        tile.x.div_euclid(CHUNK_TILES),
        tile.y.div_euclid(CHUNK_TILES),
    )
}

fn step(tile: TileCoord, direction: u8) -> TileCoord {
    let (x, y) = search::neighbor_offset(direction);
    TileCoord::new(tile.x + x, tile.y + y)
}

impl March<'_> {
    fn clear(&self, at: TileCoord, delta: (i32, i32)) -> Result<bool, Terminal> {
        search::neighbor_clear(self.terrain, self.overlay, at, delta, self.cancelled)
    }

    /// Take diagonal steps first. A blocked ray is only a request for a
    /// corridor. No part of a failed ray is dispatched.
    fn ray(
        &self,
        mut at: TileCoord,
        end: TileCoord,
        limit: usize,
    ) -> Result<Option<Vec<u8>>, Terminal> {
        let mut path = Vec::new();
        let partial = at.x.abs_diff(end.x).max(at.y.abs_diff(end.y)) as usize > limit;
        while at != end && path.len() < limit {
            let dx = (end.x - at.x).signum();
            let dy = (end.y - at.y).signum();
            let next = TileCoord::new(at.x + dx, at.y + dy);
            // Until the last tile of a ray is in sight, stay in the same
            // strong component. A one-way diagonal may lead into a pocket.
            if !self.clear(at, (dx, dy))? || (partial && !self.clear(next, (-dx, -dy))?) {
                return Ok(None);
            }
            path.push(search::direction_index(dx, dy).ok_or(Terminal::InvalidDestination)?);
            at = next;
        }
        Ok(Some(path))
    }

    /// A blocked local order needs a way round a tree, not the chunk's
    /// designated entrance. A dense cost field spanning both endpoints
    /// repairs short bends even across a portal seam. Allow four extra
    /// tiles on ordinary ground and a longer approach along a riverbank
    /// to reach a deck. A larger detour uses the shared graph.
    fn bend(&self, from: TileCoord, end: TileCoord) -> Result<Option<Vec<u8>>, Terminal> {
        let span = from.x.abs_diff(end.x).max(from.y.abs_diff(end.y));
        if span == 0
            || span > self.terrain.bend_radius().min(24)
            || !search::checked_walkable(self.terrain, self.overlay, end, self.cancelled)?
        {
            return Ok(None);
        }
        let left = from.x.min(end.x) - (31 - (from.x - end.x).abs()) / 2;
        let top = from.y.min(end.y) - (31 - (from.y - end.y).abs()) / 2;
        let addr = |p: TileCoord| {
            let x = (p.x - left) as usize;
            let y = (p.y - top) as usize;
            (x < 32 && y < 32).then(|| y * 32 + x)
        };
        let mut best = [u16::MAX; 1024];
        let mut came = [UNSEEN; 1024];
        let Some(start) = addr(from) else {
            return Ok(None);
        };
        let straight = heuristic(from, end);
        let extra = if self.overlay.bridge_near(from) || self.overlay.bridge_near(end) {
            12
        } else {
            4
        };
        let limit = straight + extra * 1024;
        best[start] = 0;
        let mut queue = BinaryHeap::from([Reverse((straight, Reverse(0u64), from.y, from.x))]);
        while let Some(Reverse((_, Reverse(cost), y, x))) = queue.pop() {
            if (self.cancelled)() {
                return Err(Terminal::Environment(
                    crate::EnvironmentPageError::Cancelled,
                ));
            }
            let at = TileCoord::new(x, y);
            if !addr(at).is_some_and(|i| u64::from(best[i]) == cost) {
                continue;
            }
            if at == end {
                let mut path = Vec::new();
                let mut cursor = end;
                while cursor != from {
                    let i = addr(cursor).ok_or(Terminal::Unreachable)?;
                    let d = came[i];
                    if d == UNSEEN {
                        return Err(Terminal::Unreachable);
                    }
                    path.push(d);
                    cursor = step(cursor, 7 - d);
                }
                path.reverse();
                return Ok(Some(path));
            }
            let mask = self.terrain.march_mask(self.overlay, at);
            for d in 0..8 {
                if mask.is_some_and(|m| m & (1 << d) == 0) {
                    continue;
                }
                let next = step(at, d);
                let Some(i) = addr(next) else {
                    continue;
                };
                let low = cost + heuristic(at, next);
                if low >= u64::from(best[i]) {
                    continue;
                }
                let remain = heuristic(next, end);
                if low + remain > limit
                    || (mask.is_none() && !self.clear(at, search::neighbor_offset(d))?)
                {
                    continue;
                }
                let walk =
                    cost + u64::from(self.terrain.route_step_cost(at, next, self.cancelled)?);
                if walk < u64::from(best[i]) && walk + remain <= limit {
                    best[i] = walk as u16;
                    came[i] = d;
                    queue.push(Reverse((walk + remain, Reverse(walk), next.y, next.x)));
                }
            }
        }
        Ok(None)
    }

    /// First discovery fixes a parent. A tile enters the queue once, and
    /// every admitted directed edge can be walked by the actual unit.
    fn local(&self, from: TileCoord, end: TileCoord) -> Result<Option<Vec<u8>>, Terminal> {
        let key = chunk(from);
        if key != chunk(end) {
            return Ok(None);
        }
        let mut parent = [UNSEEN; CELLS];
        parent[index(from)] = 8;
        let mut open = BinaryHeap::from([Reverse((0_u64, 0_u64, from))]);
        while let Some(Reverse((_, walked, at))) = open.pop() {
            if (self.cancelled)() {
                return Err(Terminal::Environment(
                    crate::EnvironmentPageError::Cancelled,
                ));
            }
            let mask = self.terrain.march_mask(self.overlay, at);
            for direction in 0..8 {
                if mask.is_some_and(|bits| bits & (1 << direction) == 0) {
                    continue;
                }
                let next = step(at, direction);
                if chunk(next) != key || parent[index(next)] != UNSEEN {
                    continue;
                }
                if mask.is_none() && !self.clear(at, search::neighbor_offset(direction))? {
                    continue;
                }
                parent[index(next)] = direction;
                if next == end {
                    let mut path = Vec::new();
                    let mut cursor = end;
                    while cursor != from {
                        let d = parent[index(cursor)];
                        path.push(d);
                        cursor = step(cursor, 7 - d);
                    }
                    path.reverse();
                    return Ok(Some(path));
                }
                let cost = walked + heuristic(at, next);
                open.push(Reverse((cost + 2 * heuristic(next, end), cost, next)));
            }
        }
        Ok(None)
    }
}

impl RoutePlanner {
    /// A column takes only the first safe leg. Do not spend a whole tick
    /// finding the nearest reachable point on another continent.
    pub fn scout_first_leg(&mut self) {
        self.look = Look::Scout;
    }

    /// Straight ahead is known to end at a wall or a shore: wait for the
    /// whole road around it before the first step.
    pub fn whole_road(&mut self) {
        self.look = Look::Whole;
        self.road_pending = true;
    }

    /// True for a scout that settled the forward tree only in part.
    pub fn scout_limited(&self) -> bool {
        self.truncated
    }

    /// Bounds of local work, padded for step rules. Only a result that
    /// passes can_cache_locally may be reused after a change outside.
    pub fn explored_area(&self) -> aoe_core::TileRect {
        let (mut min, mut max) = self.bounds.unwrap_or((self.origin, self.origin));
        for tile in [self.origin, self.destination] {
            min = TileCoord::new(min.x.min(tile.x), min.y.min(tile.y));
            max = TileCoord::new(max.x.max(tile.x), max.y.max(tile.y));
        }
        aoe_core::TileRect::new(
            TileCoord::new(min.x - 2, min.y - 2),
            TileCoord::new(max.x + 3, max.y + 3),
        )
    }

    /// A dormant formation consumes one shared leg and keeps its tiles,
    /// never a separate speculative planner for every soldier.
    pub fn first_march(
        terrain: &dyn RouteTerrain,
        overlay: &ResourceOverlay,
        from: TileCoord,
        goal: TileCoord,
    ) -> (super::RoutePlannerPoll, u32) {
        let mut planner = Self::new(from, goal, super::MAX_ROUTE_PLANNER_WORK);
        let poll = planner.poll(terrain, overlay, super::MAX_ROUTE_PLANNER_WORK, &|| false);
        (poll, planner.work())
    }

    /// Corridors read ground outside the route's bounds. A newly opened
    /// shortcut there can change the walk, even if all its steps stay legal.
    pub fn can_cache_locally(&self) -> bool {
        !self.corridor_used && self.certified_destination().is_none()
    }

    /// Pay for the whole proved path over as many polls as needed. Slicing
    /// the walk and starting a fresh ray at the cut can lead back into the
    /// same cul-de-sac indefinitely.
    fn charge_march(&mut self, budget: u32) -> Result<(), Terminal> {
        let path = self.reconstruction.as_ref().ok_or(Terminal::SearchLimit)?;
        let steps = (path.directions.len() as u32).max(1);
        let take = budget.min(steps.min(self.max_work).saturating_sub(self.leg_work));
        self.leg_work += take;
        self.work = self.work.saturating_add(take);
        if self.leg_work < steps {
            if budget > take && self.leg_work == self.max_work {
                return Err(Terminal::SearchLimit);
            }
            return Ok(());
        }
        self.complete_reconstruction(true)
    }

    pub(super) fn march(
        &mut self,
        (answers, tick, generator): Graph<'_>,
        terrain: &dyn RouteTerrain,
        overlay: &ResourceOverlay,
        budget: u32,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<(), Terminal> {
        if self.reconstruction.is_some() {
            return self.charge_march(budget);
        }
        if self.max_work == 0 {
            return Err(Terminal::SearchLimit);
        }
        self.marching = true;
        let from = self.leg_origin;
        if !search::checked_walkable(terrain, overlay, from, cancelled)? {
            return Err(Terminal::InvalidDestination);
        }
        let ground = March {
            terrain,
            overlay,
            cancelled,
        };
        let limit = super::ROUTE_LEG_PROGRESS_TILES as usize;
        while self.guidance.front() == Some(&from) {
            self.guidance.pop_front();
        }
        let destination = self.effective_destination();
        let nearby = self.guidance.is_empty() && terrain.roads_near(from, destination);
        // The answer reads roads beside the way: it is this order's own.
        self.corridor_used |= nearby;
        // A road cannot join separate shores. Leave it to the corridor
        // to find the reachable end. Unknown ground and lands joined by
        // a bridge still get the ordinary road comparison.
        let roads = nearby && !generator.lands_apart(overlay, from, destination);
        let graph = (answers, tick, generator);
        let mut rejected = None;
        if !roads {
            self.road.kept = None;
        } else if !self.road_pending {
            let walk = heuristic(from, destination);
            // A price kept across polls may have read different ground.
            let fresh = self.road.kept.is_none() && destination == self.destination;
            match self.take_road(graph, &ground, walk)? {
                roads::Choice::Unproved => return Ok(()),
                roads::Choice::Left => rejected = fresh.then_some(walk),
                roads::Choice::Taken => {}
            }
        }
        let direct = if self.road_pending {
            None
        } else {
            ground.ray(from, self.leg_target(), limit)?
        };
        let mut directions = if let Some(path) = direct {
            path
        } else {
            self.corridor_used = true;
            // A detour to an arbitrary portal is a poor approach to a
            // nearby work site. Search across the seam before taking one.
            let mut path = if self.road_pending {
                None
            } else if self.guidance.is_empty() {
                ground.bend(from, self.effective_destination())?
            } else if let Some(&via) = self.guidance.front() {
                ground.local(from, via)?
            } else {
                None
            };
            if path.is_none() {
                let Some((corridor, limited)) = answers.corridor(
                    generator,
                    overlay,
                    from,
                    self.destination,
                    (tick, self.look),
                    cancelled,
                )?
                else {
                    // The road is still being proved: ask again next tick.
                    self.road_pending = true;
                    return Ok(());
                };
                self.road_pending = false;
                self.truncated = limited;
                let Some(&end) = corridor.last() else {
                    return Err(Terminal::InvalidDestination);
                };
                // Keep the true destination after a provisional leg. Only
                // a completed proof can certify a different final tile.
                self.resolved_destination =
                    (!limited && self.look != Look::Scout && end != self.destination)
                        .then_some(end);
                self.resolved_disconnection = self
                    .resolved_destination
                    .map(|_| Box::new((from, overlay.navigation_stamp())));
                self.guidance = corridor
                    .iter()
                    .copied()
                    .skip_while(|&at| at == from)
                    .collect();
                // Round a lake or a wood the road can be the short way even
                // where it leads aside. Portals lie off the shortest line,
                // so a road must beat this way clearly.
                let mut plain = None;
                // The cheapest road just lost to the straight walk on
                // this same ground. Ask again only for a looser price.
                let detour = (roads && !limited && end == self.destination)
                    .then(|| roads::length(from, &corridor) * 17 / 20)
                    .filter(|&walk| rejected.is_none_or(|first| walk > first));
                if let Some(walk) = detour {
                    let around = self.guidance.clone();
                    match self.take_road(graph, &ground, walk)? {
                        roads::Choice::Unproved => {
                            // Still no first step before the whole road is
                            // known: the next poll comes back here.
                            self.road_pending = true;
                            self.guidance.clear();
                            return Ok(());
                        }
                        roads::Choice::Taken => plain = Some(around),
                        roads::Choice::Left => {}
                    }
                }
                loop {
                    if let Some(&via) = self.guidance.front() {
                        path = ground.ray(from, via, limit)?;
                        if path.is_none() {
                            path = ground.local(from, via)?;
                        }
                    }
                    if path.is_some() {
                        break;
                    }
                    // No first step towards the road: go the way without it.
                    let Some(around) = plain.take() else {
                        break;
                    };
                    self.guidance = around;
                }
            }
            let Some(path) = path else {
                self.nearest_reached = Some(from);
                self.work = self.work.saturating_add(1);
                return Err(Terminal::Unreachable);
            };
            path
        };
        self.follow_road(&ground, &mut directions, limit)?;
        let mut at = from;
        let mut costs = Vec::with_capacity(directions.len());
        let pending = directions.len() > budget as usize;
        let mut reverse_tiles = Vec::with_capacity(if pending { directions.len() + 1 } else { 1 });
        self.include_bounds(at);
        for &direction in &directions {
            if pending {
                reverse_tiles.push(at);
            }
            let next = step(at, direction);
            costs.push(
                u16::try_from(terrain.route_step_cost(at, next, cancelled)?)
                    .map_err(|_| Terminal::Unreachable)?,
            );
            at = next;
            self.include_bounds(at);
        }
        // The shared terrain solve is physical work. Charge each order for
        // the steps it accepts, identically on cache hits and misses.
        reverse_tiles.push(at);
        reverse_tiles.reverse();
        self.pocket_checked = true;
        self.validation_step = 2;
        self.guidance_checked = true;
        self.reconstruction = Some(super::ReconstructionState {
            current: at,
            reverse_tiles,
            phase: super::ReconstructionPhase::Convert { next_index: 0 },
            directions,
            costs,
        });
        self.charge_march(budget)
    }
}
