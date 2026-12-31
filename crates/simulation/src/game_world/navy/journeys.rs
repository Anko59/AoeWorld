//! Shore rendezvous retain ordinary unit movement and its deterministic budgets.
use super::*;
use crate::{GameWorldError, Terrain};
use aoe_core::TileRect;
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap},
};

type Shore = (TileCoord, TileCoord);
type SearchNode = (TileCoord, bool);
type ShoreRecord = (u32, Option<Shore>);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Journey {
    pub player: PlayerId,
    pub passengers: Vec<EntityId>,
    pub land: TileCoord,
    pub water: TileCoord,
    pub unloading: bool,
}

/// The shortest way over open tiles: 10 a straight step, 14 a diagonal one.
fn tile_cost(from: TileCoord, to: TileCoord) -> u32 {
    let dx = from.x.abs_diff(to.x);
    let dy = from.y.abs_diff(to.y);
    10 * dx.max(dy) + 4 * dx.min(dy)
}

impl GameWorld {
    fn dry_shore(&self, tile: TileCoord) -> bool {
        matches!(&self.terrain, Terrain::Map { generator, .. }
            if generator.tile_at(tile).is_some_and(|t| t.water == aoe_map::WaterKind::None && t.passable))
    }

    /// A shortest combined land/water approach, with one boarding transition.
    /// The 4,096-record cap bounds discovery; actual actors use ordinary routes. Of equal ways
    /// the furthest along goes first, so open water costs a line of records and not an area.
    pub(super) fn boarding_shore(&self, land: TileCoord, ship: TileCoord) -> Option<Shore> {
        let mut records: BTreeMap<SearchNode, ShoreRecord> =
            BTreeMap::from([((land, false), (0, None))]);
        let mut open = BinaryHeap::from([Reverse((
            tile_cost(land, ship),
            Reverse(0_u32),
            land.y,
            land.x,
            false,
        ))]);
        while let Some(Reverse((_, Reverse(cost), y, x, naval))) = open.pop() {
            let at = TileCoord::new(x, y);
            let &(known, shore) = records.get(&(at, naval))?;
            if cost != known {
                continue;
            }
            if naval && at == ship {
                return shore;
            }
            for (dx, dy) in [
                (0, -1),
                (-1, 0),
                (1, 0),
                (0, 1),
                (-1, -1),
                (1, -1),
                (-1, 1),
                (1, 1),
            ] {
                let next = TileCoord::new(x + dx, y + dy);
                let next_cost = cost + if dx == 0 || dy == 0 { 10 } else { 14 };
                let land_step =
                    !naval && self.unit_step_clear(UnitKind::Villager, at, next).ok()?;
                let boat_step = if naval {
                    self.unit_step_clear(UnitKind::TransportShip, at, next)
                        .ok()?
                } else {
                    self.dry_shore(at)
                        && self
                            .unit_tile_passable(UnitKind::TransportShip, next, &|| false)
                            .ok()?
                };
                for domain in [false, true] {
                    if !(if domain { boat_step } else { land_step }) {
                        continue;
                    }
                    let key = (next, domain);
                    if records.get(&key).is_some_and(|r| r.0 <= next_cost)
                        || (records.len() >= 4_096 && !records.contains_key(&key))
                    {
                        continue;
                    }
                    let next_shore = if domain && !naval {
                        Some((at, next))
                    } else {
                        shore
                    };
                    records.insert(key, (next_cost, next_shore));
                    open.push(Reverse((
                        next_cost + tile_cost(next, ship),
                        Reverse(next_cost),
                        next.y,
                        next.x,
                        domain,
                    )));
                }
            }
        }
        None
    }

    /// The water beside `land` where a ship coming from `ship` lands its people: the nearest
    /// one no other ship rests on, for ships at rest never make room. The way there is an
    /// ordinary route, so the shore may be as far away as the sea reaches.
    pub(super) fn unloading_shore(&self, land: TileCoord, ship: TileCoord) -> Option<TileCoord> {
        if !self.dry_shore(land)
            || !self
                .unit_tile_passable(UnitKind::Villager, land, &|| false)
                .ok()?
        {
            return None;
        }
        if adjacent(land, ship) {
            return Some(ship);
        }
        let mut resting = Vec::new();
        let near = TileRect::from_xywh(land.x - 2, land.y - 2, 5, 5)
            .clamp(self.config.width_tiles, self.config.height_tiles);
        self.visit_units_in_rect(near, |unit| {
            let tile = unit.position.tile_floor();
            if unit.kind.is_naval() && unit.hp > 0 && !unit.moving && tile != ship {
                resting.push(tile);
            }
        });
        (-1..=1)
            .flat_map(|dy| (-1..=1).map(move |dx| TileCoord::new(land.x + dx, land.y + dy)))
            .filter(|&berth| {
                self.unit_tile_passable(UnitKind::TransportShip, berth, &|| false)
                    .unwrap_or(false)
                    && !self.naval_route_disconnected(ship, berth)
            })
            .min_by_key(|&berth| {
                let way = tile_cost(land, berth) + tile_cost(berth, ship);
                (resting.contains(&berth), way, berth.y, berth.x)
            })
    }

    fn may_board(&self, player: PlayerId, id: EntityId) -> bool {
        self.unit(id)
            .is_some_and(|u| u.hp > 0 && u.player == player)
            && !self.embarked(id)
            && !self.is_deserter(id)
    }

    /// Those already on their way to the ship who can walk to `land` too, together with `called`;
    /// `called` alone when the ship has no room for both.
    pub(super) fn with_waiting_passengers(
        &self,
        ship: EntityId,
        player: PlayerId,
        called: &BTreeSet<EntityId>,
        land: TileCoord,
    ) -> BTreeSet<EntityId> {
        let walks = |id| {
            self.unit(id).is_some_and(|u| {
                aoe_map::LandBucket::for_radius(u.kind.collision_radius()).is_none_or(|bucket| {
                    self.land_reachable(player, bucket, u.position.tile_floor(), land) == Ok(true)
                })
            })
        };
        let mut all = called.clone();
        if let Some(job) = self.economy.transport_journeys.get(&ship)
            && !job.unloading
        {
            all.extend(
                job.passengers
                    .iter()
                    .filter(|&&id| self.may_board(player, id) && walks(id)),
            );
        }
        if all.len() > self.transport_open_seats(ship) {
            return called.clone();
        }
        all
    }

    /// The trips a save keeps, each with its ship.
    pub(crate) fn saved_journeys(&self) -> Vec<(EntityId, Journey)> {
        let trips = self.economy.transport_journeys.iter();
        trips.map(|(&ship, job)| (ship, job.clone())).collect()
    }

    /// After the orders of everybody: each order given again ends the trip of who gets it.
    pub(crate) fn restore_journeys(&mut self, trips: Vec<(EntityId, Journey)>) {
        for (ship, job) in trips {
            if self.validate_transport(job.player, ship).is_ok() {
                self.economy.transport_journeys.insert(ship, job);
            }
        }
    }

    pub(crate) fn cancel_transport_journey(&mut self, id: EntityId) {
        self.economy
            .transport_journeys
            .retain(|ship, job| *ship != id && !job.passengers.contains(&id));
    }

    pub(super) fn queue_transport_journey(&mut self, ship: EntityId, job: Journey) {
        for id in job.passengers.iter().copied().chain(std::iter::once(ship)) {
            let index = self.lookup[&id];
            self.stop_unit_orders(index);
            self.cancel_hunt(id);
        }
        self.economy.transport_journeys.insert(ship, job);
    }

    pub(crate) fn advance_transports(&mut self, changed: &mut Vec<EntityId>) {
        let ships = self
            .economy
            .transport_journeys
            .keys()
            .copied()
            .collect::<Vec<_>>();
        self.passes
            .record(crate::game_world::Pass::AdvanceTransports, ships.len());
        for ship in ships {
            let Some(mut job) = self.economy.transport_journeys.remove(&ship) else {
                continue;
            };
            let Ok(water) = self.validate_transport(job.player, ship) else {
                continue;
            };
            // Who died or changed sides on the way is not waited for; the others still board.
            job.passengers.retain(|&id| self.may_board(job.player, id));
            if !job.unloading && job.passengers.is_empty() {
                continue;
            }
            // Board arrivals as they reach the bank. Physical avoidance keeps
            // a group from stacking on one rendezvous tile; each boarding frees
            // that approach for the passengers still on their way.
            if water == job.water && !job.unloading {
                let ready = job
                    .passengers
                    .iter()
                    .copied()
                    .filter(|id| {
                        self.unit(*id)
                            .is_some_and(|u| adjacent(u.position.tile_floor(), water))
                    })
                    .collect::<Vec<_>>();
                if !ready.is_empty() && self.issue_load(job.player, &ready, ship).is_ok() {
                    changed.push(ship);
                    changed.extend(&ready);
                    job.passengers.retain(|id| !ready.contains(id));
                    if job.passengers.is_empty() {
                        continue;
                    }
                }
            }
            let there = if job.unloading {
                adjacent(water, job.land)
            } else {
                water == job.water
                    && job.passengers.iter().all(|id| {
                        self.unit(*id)
                            .is_some_and(|u| adjacent(u.position.tile_floor(), water))
                    })
            };
            if there {
                let cargo = self.transport_cargo(ship).to_vec();
                let result = if job.unloading {
                    self.issue_unload(job.player, ship, job.land)
                } else {
                    self.issue_load(job.player, &job.passengers, ship)
                };
                if result.is_ok() {
                    changed.push(ship);
                    changed.extend(job.passengers);
                    changed.extend(cargo);
                }
                continue;
            }
            // Another ship came to rest in the berth first: look for a free one.
            if job.unloading
                && self.unit(ship).is_some_and(|u| !u.moving && !u.planning)
                && let Some(berth) = self.unloading_shore(job.land, water)
            {
                job.water = berth;
            }
            let mut failed = false;
            for (id, target) in std::iter::once((ship, job.water)).chain(
                job.passengers
                    .iter()
                    .map(|id| (*id, job.land))
                    .filter(|_| !job.unloading),
            ) {
                let Some(u) = self.unit(id) else {
                    failed = true;
                    break;
                };
                if u.position.tile_floor() != target && !u.moving && !u.planning {
                    let result = WorldPosition::from_tile_center(target)
                        .map_err(|_| GameWorldError::InvalidPosition)
                        .and_then(|at| self.issue_task_move(id, at));
                    match result {
                        Ok(_) => {
                            self.units[self.lookup[&id]].state.task = UnitTask::Moving;
                            changed.push(id);
                        }
                        Err(_) => {
                            failed = true;
                            break;
                        }
                    }
                }
            }
            if !failed {
                self.economy.transport_journeys.insert(ship, job);
            }
        }
    }
}
