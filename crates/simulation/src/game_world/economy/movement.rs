use super::VILLAGE_RULES;
use crate::{GameWorld, UnitKind};
use aoe_core::{FIXED_SUBUNITS_PER_TILE, TileCoord};

/// Chebyshev tiles from a resource within which a blocked approach may
/// choose another free work spot.
const WORKSITE_TILES: u32 = 3;

/// A walker on a road covers this much ground in the time it covers
/// `ROAD_REST` off it: 60 % more.
const ROAD_PACE: u64 = 8;
const ROAD_REST: u64 = 5;

/// The pace of a walker of `speed`, on a road or off it.
#[inline]
pub(crate) fn road_pace((speed, per): (u64, u64), on_road: bool) -> (u64, u64) {
    if on_road {
        (speed * ROAD_PACE / ROAD_REST, per)
    } else {
        (speed, per)
    }
}

/// The distance off the road that takes as long as `length` on it.
#[inline]
pub(crate) fn road_cost(length: u64) -> u64 {
    length * ROAD_REST / ROAD_PACE
}

/// How far a walker on a road comes in the time of `length` off it.
#[inline]
pub(crate) fn road_reach(length: u64) -> u64 {
    length * ROAD_PACE / ROAD_REST
}

impl GameWorld {
    pub(crate) fn gather_tile(&self, id: aoe_core::EntityId) -> Option<TileCoord> {
        self.economy.gatherers.get(&id).map(|t| t.tile)
    }

    /// Work approaches share continuous escape steps and local corner exits.
    pub(crate) fn has_work_task(&self, id: aoe_core::EntityId) -> bool {
        self.economy.gatherers.contains_key(&id) || self.economy.builders.contains_key(&id)
    }

    pub(crate) fn land_resource_approach(&self, index: usize) -> bool {
        let unit = self.units[index].state;
        unit.kind == UnitKind::Villager
            && self.economy.gatherers.get(&unit.id).is_some_and(|task| {
                task.phase == super::GatherPhase::Approaching
                    && task.farm.is_none()
                    && task.animal.is_none()
                    && task.fish.is_none()
            })
    }

    /// Reassign an obstructed work approach to a physically free legal slot.
    /// `Some(false)` proves this bounded job perimeter is currently full.
    pub(crate) fn redirect_gather_arrival(&mut self, index: usize) -> Option<bool> {
        let unit = self.units[index].state;
        let task = self.economy.gatherers.get(&unit.id)?;
        if task.phase == super::GatherPhase::Approaching {
            // Away from the worksite an obstruction is traffic: local steering
            // and yielding handle it. Re-issuing the approach there restarted
            // a static route search every few ticks for thousands of workers
            // in a crowded village, and reset the obstruction memory that
            // drives lateral escapes.
            let target = task.tile;
            let here = unit.position.tile_floor();
            if here.x.abs_diff(target.x) > WORKSITE_TILES
                || here.y.abs_diff(target.y) > WORKSITE_TILES
            {
                return None;
            }
            let current = self.units[index].order.map(|o| o.destination);
            let best = self.resource_work_spot(unit.id, target);
            if let Some(at) = best.filter(|best| Some(*best) == current) {
                if self.units[index]
                    .obstruction
                    .is_some_and(|o| o.blocked >= 16)
                    && !self.interaction_line_clear(unit.kind, unit.position, at)
                    && self.repick_obstructed_gatherer(unit.id)
                {
                    self.units[index].obstruction = None;
                }
                return Some(true);
            }
            let obstruction = self.units[index].obstruction;
            let queue = self.move_queues.remove(&unit.id);
            let attempt = self.approach_resource(unit.id, target);
            let unavailable = matches!(
                &attempt,
                Err(super::EconomyError::Movement(
                    crate::GameWorldError::Unreachable
                ))
            );
            let success = attempt.is_ok() || self.repick_obstructed_gatherer(unit.id);
            let changed_node = self
                .economy
                .gatherers
                .get(&unit.id)
                .is_some_and(|t| t.tile != target);
            self.units[index].obstruction = if changed_node { None } else { obstruction };
            if let Some(queue) = queue {
                self.move_queues.insert(unit.id, queue);
            }
            if success {
                let at = self
                    .movement_order(unit.id)
                    .map_or(unit.position, |o| o.destination);
                self.economy.gatherers.set_work_position(unit.id, at);
                self.index_destination(unit.id);
            }
            return if success {
                Some(true)
            } else if unavailable
                && self.land_resource_approach(index)
                && current.is_some_and(|at| !self.work_queue_point_clear(index, at))
            {
                Some(false)
            } else {
                // A spent route/search budget is not proof that the job is full.
                None
            };
        }
        let footprint = match task.phase {
            super::GatherPhase::Approaching => {
                aoe_core::TileRect::new(task.tile, TileCoord::new(task.tile.x + 1, task.tile.y + 1))
            }
            super::GatherPhase::Returning => self.building(task.dropoff?)?.footprint,
            _ => return None,
        };
        let mut slots = super::placement::perimeter(footprint);
        slots.sort_by_key(|tile| {
            (
                super::placement::distance_squared(unit.position.tile_floor(), *tile),
                tile.y,
                tile.x,
            )
        });
        let destination = slots.iter().copied().find_map(|tile| {
            let at = aoe_core::WorldPosition::from_tile_center(tile).ok()?;
            (self.config.valid_ground_position(at)
                && !self.economy.blocked_tiles.contains(&tile)
                && !self.work_spot_busy(tile, unit.id)
                && self
                    .unit_tile_passable(unit.kind, tile, &|| false)
                    .unwrap_or(false)
                && self.arrival_point_free(index, at))
            .then_some(at)
        });
        let Some(destination) = destination else {
            // Moving traffic may clear a slot: only settled occupants prove
            // that the worksite has no capacity for another worker.
            let full = slots.into_iter().all(|tile| {
                let Ok(at) = aoe_core::WorldPosition::from_tile_center(tile) else {
                    return true;
                };
                !self.config.valid_ground_position(at)
                    || self.economy.blocked_tiles.contains(&tile)
                    || !self
                        .unit_tile_passable(unit.kind, tile, &|| false)
                        .unwrap_or(false)
                    || self.arrival_tile_has_idle(index, at)
            });
            return Some(!full);
        };
        if self.units[index]
            .order
            .is_none_or(|o| o.destination != destination)
        {
            let obstruction = self.units[index].obstruction;
            let queue = self.move_queues.remove(&unit.id);
            let _ = self.issue_task_move(unit.id, destination);
            self.units[index].obstruction = obstruction;
            if let Some(queue) = queue {
                self.move_queues.insert(unit.id, queue);
            }
        }
        Some(true)
    }

    /// A blocked approach may finish on any legal spot for this exact job.
    pub(crate) fn at_gather_arrival(&self, index: usize) -> bool {
        let unit = self.units[index].state;
        let tile = unit.position.tile_floor();
        self.economy
            .gatherers
            .get(&unit.id)
            .is_some_and(|task| match task.phase {
                super::GatherPhase::Approaching => {
                    // Settlement separately proves actual full-body clearance.
                    self.at_work_position(unit.id, task.tile)
                }
                super::GatherPhase::Returning => task
                    .dropoff
                    .and_then(|id| self.building(id))
                    .is_some_and(|b| {
                        b.player == unit.player
                            && super::placement::perimeter(b.footprint).contains(&tile)
                    }),
                _ => false,
            })
    }

    pub fn movement_speed(&self, kind: UnitKind, player: aoe_core::PlayerId) -> (u64, u64) {
        self.movement_speed_with(kind, self.player_economy(player))
    }

    /// Whether `at` gives a walker of `kind` the pace of a road.
    #[inline]
    pub(crate) fn on_road(&self, kind: UnitKind, at: aoe_core::WorldPosition) -> bool {
        !self.economy.roads.is_empty()
            && !kind.is_naval()
            && self.economy.roads.contains(&at.tile_floor())
    }

    /// Apply the same tile-local bonus to ordinary movers and formation members.
    #[inline]
    pub(crate) fn road_speed(
        &self,
        kind: UnitKind,
        at: aoe_core::WorldPosition,
        speed: (u64, u64),
    ) -> (u64, u64) {
        road_pace(speed, self.on_road(kind, at))
    }

    /// What a straight walk between two tiles costs, in thousandths of the
    /// same walk with no road under it. For a walk that is timed, not made.
    pub(crate) fn road_share(&self, kind: UnitKind, from: TileCoord, to: TileCoord) -> u64 {
        if self.economy.roads.is_empty() || kind.is_naval() {
            return 1_000;
        }
        let (dx, dy) = (i64::from(to.x - from.x), i64::from(to.y - from.y));
        let steps = dx.abs().max(dy.abs()).max(1);
        let on = (0..steps)
            .filter(|k| {
                self.economy.roads.contains(&TileCoord::new(
                    from.x + (dx * k / steps) as i32,
                    from.y + (dy * k / steps) as i32,
                ))
            })
            .count() as u64;
        let steps = steps as u64;
        (1_000 * (steps - on) + road_cost(1_000 * on)) / steps
    }

    /// `movement_speed` for an already fetched owner economy.
    pub(crate) fn movement_speed_with(
        &self,
        kind: UnitKind,
        economy: Option<super::PlayerEconomy>,
    ) -> (u64, u64) {
        if kind == UnitKind::Scout && economy.is_none() {
            return (
                self.config.move_speed_subunits_per_tick as u64,
                self.config.move_speed_subunits_per_tick_denominator,
            );
        }
        let researched = economy.map_or(0, |p| p.researched);
        let imported = economy.and_then(|seat| {
            kind.is_imported()
                .then(|| self.imported_unit_with_research(seat.player, kind, researched))
                .flatten()
        });
        let stats = imported.map_or_else(
            || {
                economy.map_or_else(
                    || crate::unit_combat(kind),
                    |seat| self.base_unit_stats(seat.player, kind),
                )
            },
            |(row, _)| &row.combat,
        );
        if kind == UnitKind::FishingShip && stats.speed_hundredths.is_none() {
            return (
                u64::from(super::super::combat::FISHING_SHIP_SPEED_HUNDREDTHS)
                    * FIXED_SUBUNITS_PER_TILE as u64,
                100 * u64::from(self.config.tick_hz),
            );
        }
        let hundredths = if let Some((row, known)) = imported {
            stats.speed_hundredths.map(|speed| {
                crate::civilisation::native_stat_value(
                    &row.stat_effects,
                    crate::civilisation::NativeUnitStat::Speed,
                    known,
                    i64::from(speed),
                )
                .max(0) as u32
            })
        } else {
            super::super::combat::military::apply_movement_speed(
                kind,
                stats.speed_hundredths,
                economy.is_some_and(|p| p.age >= crate::Age::Feudal),
                researched,
            )
        };
        let hundredths = hundredths.map(|speed| {
            if imported.is_some() {
                return speed;
            }
            let speed = if kind.is_naval() {
                super::super::combat::military::naval_speed(kind, speed, researched)
            } else {
                speed
            };
            if let Some(seat) = economy
                && researched != 0
            {
                return crate::civilisation::native_stat_value(
                    self.stock_unit_effects(seat.player, kind),
                    crate::civilisation::NativeUnitStat::Speed,
                    researched,
                    i64::from(speed),
                )
                .max(0) as u32;
            }
            speed
        });
        if let Some(hundredths) = hundredths {
            (
                u64::from(hundredths) * FIXED_SUBUNITS_PER_TILE as u64,
                100 * u64::from(self.config.tick_hz),
            )
        } else if kind == UnitKind::Scout {
            (
                self.config.move_speed_subunits_per_tick as u64,
                self.config.move_speed_subunits_per_tick_denominator,
            )
        } else {
            (
                u64::from(VILLAGE_RULES.villager_speed_numerator)
                    * FIXED_SUBUNITS_PER_TILE as u64
                    * u64::from(crate::game_world::research::villager_speed_percent(
                        researched,
                    )),
                u64::from(VILLAGE_RULES.villager_speed_denominator)
                    * u64::from(self.config.tick_hz)
                    * 100,
            )
        }
    }

    pub(crate) fn work_position_preserved(
        &self,
        id: aoe_core::EntityId,
        at: aoe_core::WorldPosition,
    ) -> bool {
        // Builders keep touching their site, as gatherers their resource.
        if let Some(unit) = self.unit(id)
            && matches!(
                unit.task,
                super::UnitTask::Building | super::UnitTask::Seeding
            )
            && let Some(job) = self.economy.builders.get(&id)
            && let Some(site) = self.building(job.building)
            && !crate::game_world::movement_step::slots::within_work_reach(
                unit.kind,
                at,
                site.footprint,
            )
        {
            return false;
        }
        self.economy.gatherers.get(&id).is_none_or(|task| {
            if task.phase != super::GatherPhase::Gathering || task.farm.is_some() {
                return true;
            }
            let Some(unit) = self.unit(id) else {
                return false;
            };
            let r = i64::from(
                unit.kind.collision_radius() + if unit.kind.is_naval() { 256 } else { 104 },
            );
            let rect = aoe_core::TileRect::from_xywh(task.tile.x, task.tile.y, 1, 1);
            !rect.contains(at.tile_floor())
                && crate::game_world::movement_step::slots::footprint_distance_squared(at, rect)
                    <= r * r
        })
    }

    pub(crate) fn work_separation_clear(&self, id: aoe_core::EntityId, tile: TileCoord) -> bool {
        let unit = self.unit(id);
        if unit.is_some_and(|u| u.position.tile_floor() != tile)
            && self.economy.gatherers.contains_key(&id)
            && self.work_spot_busy(tile, id)
        {
            return false;
        }
        self.economy.gatherers.get(&id).is_none_or(|task| {
            !matches!(
                task.phase,
                super::GatherPhase::Gathering | super::GatherPhase::Approaching
            ) || match task.farm {
                Some(farm) => self.farm_work_tiles(farm, task.tile).contains(tile),
                None => tile.x.abs_diff(task.tile.x) <= 1 && tile.y.abs_diff(task.tile.y) <= 1,
            }
        })
    }

    pub(crate) fn building_step_clear(&self, from: TileCoord, to: TileCoord) -> bool {
        if self.economy.blocked_tiles.is_empty() {
            return true;
        }
        !self.economy.blocked_tiles.contains(&to)
            && (from.x == to.x
                || from.y == to.y
                || (!self
                    .economy
                    .blocked_tiles
                    .contains(&TileCoord::new(from.x, to.y))
                    && !self
                        .economy
                        .blocked_tiles
                        .contains(&TileCoord::new(to.x, from.y))))
    }
}
