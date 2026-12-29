//! Arrival times for one refill. A queue is shared by all its kinds. Only
//! producers that could win even at road speed need a route.
use super::super::training_exits;
use super::*;
use crate::game_world::economy::{placement::perimeter, road_cost};
use aoe_core::{FIXED_SUBUNITS_PER_TILE, TileCoord};
use aoe_map::LandBucket;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Offers {
    sites: BTreeMap<EntityId, Site>,
    by_time: BTreeSet<(u64, EntityId)>,
    // During admission queues only grow. Remove full producers once,
    // keeping their next starts in time order for this entire line.
    reserved: Vec<(u64, EntityId, u64)>,
    fastest: u64,
}

struct Site {
    kind: UnitKind,
    goal: Option<TileCoord>,
    train: u64,
    rate: u64,
    walk: Option<u64>,
    arrival: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Trips {
    version: u64,
    lengths: BTreeMap<(EntityId, Option<LandBucket>), Option<u64>>,
    pub(super) searches: u64,
}

impl Trips {
    pub(super) fn begin(&mut self, version: u64) {
        self.searches = 0;
        if self.version != version {
            self.version = version;
            self.lengths.clear();
        } else {
            // An unavailable terrain page can make a route temporarily unknown.
            self.lengths.retain(|_, length| length.is_some());
        }
    }
}

fn travel(world: &GameWorld, player: PlayerId, kind: UnitKind, length: u64) -> u64 {
    let (speed, ticks) = world.movement_speed(kind, player);
    length.saturating_mul(ticks).div_ceil(speed.max(1))
}

impl GameWorld {
    /// Slow producers work only on even ticks during a wood shortage.
    pub(super) fn army_queue_time(&self, building: &crate::GameBuilding, work: u64) -> u64 {
        super::super::timers::WorkClock::finish(self.tick.0, work, self.queue_is_slow(building))
            .saturating_sub(self.tick.0)
    }

    /// The same region answer selects an exit when quoting and spawning.
    /// A wall can isolate the side facing the army from the other exits.
    pub(in crate::game_world::economy::training) fn army_can_walk(
        &self,
        player: PlayerId,
        kind: UnitKind,
        from: TileCoord,
        to: TileCoord,
    ) -> bool {
        self.with_unit_regions(kind, |regions, ground| {
            regions.reachable(ground, player.0.into(), from, to)
        })
        .unwrap_or(false)
    }

    /// Whether two tiles round a building lie on one piece of ground. Asked
    /// from both ends with a bounded search, so that a closed pocket is
    /// proved from inside it; what is not proved counts as joined.
    pub(in crate::game_world::economy) fn exits_join(
        &self,
        player: PlayerId,
        kind: UnitKind,
        a: TileCoord,
        b: TileCoord,
    ) -> bool {
        let Some(bucket) = LandBucket::for_radius(kind.collision_radius()) else {
            return true;
        };
        [(a, b), (b, a)].into_iter().all(|(from, to)| {
            !matches!(
                self.land_reachable_bounded(player, bucket, from, to),
                Ok(aoe_map::RegionReachability::Unreachable)
            )
        })
    }

    /// A tile of the ground most of a building's exits share, for telling a
    /// closed pocket behind it from the way out. `None` where all exits join,
    /// and for ships. A ring that is free all round in one run asks nothing.
    pub(in crate::game_world::economy) fn open_ground(
        &self,
        player: PlayerId,
        kind: UnitKind,
        footprint: aoe_core::TileRect,
    ) -> Option<TileCoord> {
        if kind.is_naval() {
            return None;
        }
        // The free tiles of the ring, in runs that touch side by side.
        let mut runs: Vec<Vec<TileCoord>> = Vec::new();
        for tile in perimeter(footprint) {
            if self.economy.blocked_tiles.contains(&tile)
                || !self
                    .unit_tile_passable(kind, tile, &|| false)
                    .unwrap_or(false)
            {
                continue;
            }
            let (touching, mut apart): (Vec<_>, Vec<_>) = runs.into_iter().partition(|run| {
                run.iter().any(|&other| {
                    (other.x - tile.x).abs() + (other.y - tile.y).abs() == 1
                        && self.terrain.crossable(other, tile, self.config)
                })
            });
            let mut run = touching.concat();
            run.push(tile);
            apart.push(run);
            runs = apart;
        }
        if runs.len() < 2 {
            return None;
        }
        let mut sides: Vec<(TileCoord, usize)> = Vec::new();
        for run in runs {
            let joined = sides
                .iter_mut()
                .find(|side| self.exits_join(player, kind, side.0, run[0]));
            match joined {
                Some(side) => side.1 += run.len(),
                None => sides.push((run[0], run.len())),
            }
        }
        if sides.len() < 2 {
            return None;
        }
        Some(self.wider_side(kind, &sides))
    }

    /// The side with more ground. All are walked a tile at a time in turn
    /// until only one still grows: a closed pocket runs out first, and the
    /// walk costs no more than the smaller grounds. Read only where a
    /// building's exits fall apart.
    fn wider_side(&self, kind: UnitKind, sides: &[(TileCoord, usize)]) -> TileCoord {
        let mut walks: Vec<_> = sides
            .iter()
            .map(|&(tile, _)| (BTreeSet::from([(tile.x, tile.y)]), vec![tile]))
            .collect();
        while walks
            .iter()
            .filter(|walk| !walk.1.is_empty())
            .nth(1)
            .is_some()
        {
            for (seen, next) in &mut walks {
                let Some(at) = next.pop() else {
                    continue;
                };
                for (dx, dy) in [(1, 0), (0, 1), (-1, 0), (0, -1)] {
                    let tile = TileCoord::new(at.x + dx, at.y + dy);
                    if !seen.contains(&(tile.x, tile.y))
                        && !self.economy.blocked_tiles.contains(&tile)
                        && self
                            .unit_tile_passable(kind, tile, &|| false)
                            .unwrap_or(false)
                        && self.terrain.crossable(at, tile, self.config)
                    {
                        seen.insert((tile.x, tile.y));
                        next.push(tile);
                    }
                }
            }
        }
        let best = (0..sides.len()).max_by_key(|&i| {
            let (seen, next) = &walks[i];
            (
                !next.is_empty(),
                seen.len(),
                sides[i].1,
                std::cmp::Reverse(i),
            )
        });
        sides[best.unwrap_or(0)].0
    }

    /// Time the region walk, including diagonal steps and road pace. The
    /// sparse graph follows the same cliffs, bridges and gates as movement.
    pub(super) fn army_walk_length(
        &self,
        player: PlayerId,
        kind: UnitKind,
        from: TileCoord,
        to: TileCoord,
    ) -> Option<u64> {
        let leg = |a, b| {
            if a == b && from != to {
                return Some(0);
            }
            self.with_unit_regions(kind, |regions, ground| {
                regions.march_cost(ground, player.0.into(), a, b)
            })?
        };
        let walk = leg(from, to)?;
        if !kind.is_naval()
            && let Some(road) = self.army_road(player, from, to, walk)
            && let (Some(&first), Some(&last)) = (road.turns.first(), road.turns.last())
            && let (Some(start), Some(end)) = (leg(from, first), leg(last, to))
        {
            return Some(walk.min(start + road.cost + end));
        }
        Some(walk)
    }

    pub(super) fn army_offers(&self, order: &ArmyOrder, kind: UnitKind) -> Offers {
        let mut offers = Offers::default();
        let player = order.player;
        let researched = self.player_economy(player).map_or(0, |p| p.researched);
        let kind = self.upgrade_unit_kind(player, kind, researched);
        let Some(unit) = crate::civilisation::Catalogue(self.civilisation_rules(player)).unit(kind)
        else {
            return offers;
        };
        let Some(training) = self.player_unit_training(player, kind) else {
            return offers;
        };
        let goal = self.army_ground(kind, order.place);
        let owned = self
            .economy
            .dropoffs
            .range((player, BuildingKind::TownCenter)..);
        for (&(_, building), ids) in owned.take_while(|((owner, _), _)| *owner == player) {
            let Some(site) = unit.site(building) else {
                continue;
            };
            if !self.training_queue(player, building).contains(&kind) {
                continue;
            }
            let train = self.training_duration(
                player,
                building,
                kind,
                researched,
                training.seconds,
                (unit.sites.len() > 1).then_some(site.seconds),
            );
            for &id in ids {
                let Some(b) = self.building(id).filter(|b| b.hp > 0 && b.is_complete()) else {
                    continue;
                };
                let wait = b
                    .production_queue
                    .iter()
                    .map(|e| e.total_ticks.saturating_sub(e.progress_ticks))
                    .sum::<u64>();
                let to = goal.unwrap_or(order.place.tile_floor());
                let rect = b.footprint;
                let dx = to.x.abs_diff(to.x.clamp(rect.min.x - 1, rect.max.x));
                let dy = to.y.abs_diff(to.y.clamp(rect.min.y - 1, rect.max.y));
                let shortest = u64::from(dx.max(dy)) * FIXED_SUBUNITS_PER_TILE as u64;
                let seated = kind.is_councillor() || kind == UnitKind::Governor;
                let bound = if seated {
                    0
                } else {
                    travel(self, player, kind, road_cost(shortest))
                };
                let arrival = self.army_queue_time(&b, wait + train) + bound;
                offers.sites.insert(
                    id,
                    Site {
                        kind,
                        goal,
                        train,
                        rate: if self.queue_is_slow(&b) { 2 } else { 1 },
                        walk: seated.then_some(0),
                        arrival,
                    },
                );
                offers.by_time.insert((arrival, id));
            }
        }
        offers
    }
}

impl Offers {
    pub(super) fn empty(&self) -> bool {
        self.by_time.is_empty() && self.reserved.is_empty()
    }

    pub(super) fn remove(&mut self, id: EntityId) {
        if let Some(site) = self.sites.remove(&id) {
            self.by_time.remove(&(site.arrival, id));
        }
    }

    pub(super) fn changed(&mut self, id: EntityId, before: u64, after: u64) {
        if let Some(site) = self.sites.get_mut(&id) {
            self.by_time.remove(&(site.arrival, id));
            site.arrival = site.arrival - before * site.rate + after * site.rate;
            self.by_time.insert((site.arrival, id));
        }
    }

    pub(super) fn walk(
        &mut self,
        world: &GameWorld,
        order: &ArmyOrder,
        trips: &mut Trips,
        id: EntityId,
    ) -> Option<u64> {
        let site = self.sites.get_mut(&id)?;
        if let Some(walk) = site.walk {
            return Some(walk);
        }
        let kind = site.kind;
        let bucket = (!kind.is_naval())
            .then(|| LandBucket::for_radius(kind.collision_radius()).unwrap_or(LandBucket::Large));
        let length = *trips.lengths.entry((id, bucket)).or_insert_with(|| {
            let b = world.economy.buildings.get(&id)?;
            let to = site.goal?;
            let exits = training_exits(b.footprint, to);
            let from = exits.into_iter().find(|tile| {
                !world.economy.blocked_tiles.contains(tile)
                    && world
                        .unit_tile_passable(kind, *tile, &|| false)
                        .unwrap_or(false)
                    && world.army_can_walk(order.player, kind, *tile, to)
            })?;
            trips.searches += 1;
            world.army_walk_length(order.player, kind, from, to)
        });
        let Some(length) = length else {
            self.remove(id);
            return None;
        };
        let walk = travel(world, order.player, kind, length);
        self.by_time.remove(&(site.arrival, id));
        let b = world.building(id)?;
        let wait: u64 = b
            .production_queue
            .iter()
            .map(|e| e.total_ticks.saturating_sub(e.progress_ticks))
            .sum();
        site.arrival = world.army_queue_time(&b, wait + site.train) + walk;
        site.walk = Some(walk);
        self.by_time.insert((site.arrival, id));
        Some(walk)
    }

    /// Are all remaining men better off waiting for earlier starts at
    /// already full sites? Bound the count first. Only near the cutoff do
    /// we need the individual training periods, never one step per man.
    fn covered(&self, time: u64, id: EntityId, left: u64) -> bool {
        let Some(&(first, _, _)) = self.reserved.first() else {
            return false;
        };
        let count = self.reserved.len() as u64;
        if count >= left {
            return true;
        }
        if (time - first) / self.fastest + 1 < left.div_ceil(count) {
            return false;
        }
        let mut remaining = left;
        for &(start, other, period) in &self.reserved {
            let earlier = time - start + u64::from(other < id);
            remaining = remaining.saturating_sub(earlier.div_ceil(period));
            if remaining == 0 {
                return true;
            }
        }
        false
    }

    pub(super) fn next_slot(
        &mut self,
        world: &GameWorld,
        order: &ArmyOrder,
        trips: &mut Trips,
        left: u32,
    ) -> Option<EntityId> {
        loop {
            let &(time, id) = self.by_time.first()?;
            if self.covered(time, id, u64::from(left)) {
                return None;
            }
            let site = &self.sites[&id];
            if site.walk.is_none() {
                self.walk(world, order, trips, id);
            } else if world.army_queue_full(order, id) {
                let period = site.train * site.rate;
                self.fastest = if self.reserved.is_empty() {
                    period
                } else {
                    self.fastest.min(period)
                };
                self.reserved.push((time, id, period));
                self.by_time.remove(&(time, id));
            } else {
                return Some(id);
            }
        }
    }

    /// A paid waiter needs a real slot now. A faster site with no room
    /// must not conceal the next open one, even for a fully funded order.
    pub(super) fn earlier_open(
        &mut self,
        world: &GameWorld,
        order: &ArmyOrder,
        trips: &mut Trips,
        before: u64,
    ) -> Option<EntityId> {
        loop {
            let &(_, id) = self
                .by_time
                .range(..(before, EntityId(0)))
                .find(|&&(_, id)| !world.army_queue_full(order, id))?;
            if self.sites[&id].walk.is_some() {
                return Some(id);
            }
            self.walk(world, order, trips, id);
        }
    }
}
