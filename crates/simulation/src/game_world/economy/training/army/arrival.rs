//! Arrival times for one refill. A queue is shared by all its kinds. Only
//! producers that could win even at road speed need a route.
use super::super::training_exits;
use super::*;
use crate::game_world::economy::road_cost;
use aoe_core::{FIXED_SUBUNITS_PER_TILE, TileCoord};
use aoe_map::LandBucket;
use std::collections::BTreeSet;

#[derive(Default)]
pub(super) struct Offers {
    sites: BTreeMap<EntityId, Site>,
    by_time: BTreeSet<(u64, EntityId)>,
}

struct Site {
    kind: UnitKind,
    goal: Option<TileCoord>,
    train: u64,
    rate: u64,
    walk: Option<u64>,
    arrival: u64,
}

#[derive(Default)]
pub(super) struct Trips {
    lengths: BTreeMap<(EntityId, Option<LandBucket>), Option<u64>>,
    pub(super) searches: u64,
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
                // The region witness can zigzag even on open ground.
                // Price a clear ray at the movement planner's octile cost.
                if regions.clear_ray(ground, player.0.into(), a, b) {
                    return Some(aoe_map::straight_cost(a, b));
                }
                let path = regions.sparse_route(ground, player.0.into(), a, b)?;
                Some(
                    path.windows(2)
                        .map(|pair| {
                            let step = aoe_map::straight_cost(pair[0], pair[1]);
                            if !kind.is_naval() && self.economy.roads.contains(&pair[0]) {
                                road_cost(step)
                            } else {
                                step
                            }
                        })
                        .sum::<u64>(),
                )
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
        self.by_time.is_empty()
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

    /// Look past full queues only if there are enough men left to use
    /// every earlier slot there. Count those future starts arithmetically
    /// so a million-man order costs no more to plan than a small one.
    pub(super) fn next_slot(
        &mut self,
        world: &GameWorld,
        order: &ArmyOrder,
        trips: &mut Trips,
        left: u32,
    ) -> Option<EntityId> {
        let mut reserved: Vec<(u64, EntityId)> = Vec::new();
        let choice = loop {
            let Some(&(time, id)) = self.by_time.first() else {
                break None;
            };
            let mut remaining = u64::from(left);
            for &(start, other) in &reserved {
                let site = &self.sites[&other];
                let earlier = time - start + u64::from(other < id);
                remaining = remaining.saturating_sub(earlier.div_ceil(site.train * site.rate));
                if remaining == 0 {
                    break;
                }
            }
            if remaining == 0 {
                break None;
            }
            if self.sites[&id].walk.is_none() {
                self.walk(world, order, trips, id);
            } else if world.army_queue_full(order, id) {
                reserved.push((time, id));
                self.by_time.remove(&(time, id));
            } else {
                break Some(id);
            }
        };
        self.by_time.extend(reserved);
        choice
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
