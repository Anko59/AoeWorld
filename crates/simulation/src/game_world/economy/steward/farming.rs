//! Reuse every paid-for plot, then tile farms around nearby food drop-offs.
mod plots;
use super::{
    Errand, StewardWork,
    construction::{FARM_DROPOFF_DISTANCE_SQUARED, FarmRepairSite},
    rules::Budget,
    snapshot::Snapshot,
};
use crate::{BuildingKind, GameWorld};
use aoe_core::{EntityId, TileCoord, TileRect};
use aoe_map::ResourceKind;
use std::collections::BTreeSet;

/// The footprint centre, as `farm.rs` computes a farm's gather spot.
fn farm_centre(footprint: TileRect) -> TileCoord {
    TileCoord::new(
        footprint.min.x + footprint.width() / 2,
        footprint.min.y + footprint.height() / 2,
    )
}

/// Farm-sized cells needed to cover `extent` tiles: the ceiling of extent / pitch.
fn ring_cells(extent: i32, pitch: i32) -> i32 {
    (extent + pitch - 1) / pitch
}

/// How far the farm grid starts before a drop-off of `extent` tiles, so that
/// the ring stands evenly round it. A grid that starts at the building's corner
/// leaves the far corner fields of a Mill out of the delivery distance.
fn ring_margin(extent: i32, pitch: i32) -> i32 {
    (ring_cells(extent, pitch) * pitch - extent) / 2
}

impl GameWorld {
    /// Adopted farms need the same short delivery trips as newly tiled farms.
    /// Prefer an unloaded idle helper, preserving productive farmers. If no
    /// helper is available, the farmer builds and then reclaims its own plot.
    pub(super) fn steward_refresh_farms(
        &mut self,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
        changed: &mut Vec<EntityId>,
    ) {
        // Each managed worker contributes at most one Farm. Retain a reseeding
        // builder's association too, so its search survives the rebuild.
        let dropoffs: Vec<_> = s
            .buildings
            .iter()
            .filter(|b| {
                b.is_complete() && matches!(b.kind, BuildingKind::Mill | BuildingKind::TownCenter)
            })
            .map(|b| b.footprint)
            .collect();
        // Cheap tests first: kind, place and the drop-off distance on the
        // stored Farm, then the controller (a walking-zone lookup), then the
        // projection for completion. A Farm near a drop-off needs no repair.
        let mut retained = BTreeSet::new();
        let mut targets = Vec::new();
        for worker in &self.economy.steward_homes[&s.steward].workers {
            let (farm, gathering) = match self.economy.gatherers.get(worker) {
                Some(task) => match task.farm {
                    Some(farm) => (farm, true),
                    None => continue,
                },
                None => match self.economy.builders.get(worker) {
                    Some(task) => (task.building, false),
                    None => continue,
                },
            };
            let Some(stored) = self.economy.buildings.get(&farm) else {
                continue;
            };
            if stored.kind != BuildingKind::Farm || !s.home.covers(stored.footprint, 0) {
                continue;
            }
            let near = farm_centre(stored.footprint);
            if dropoffs.iter().any(|&rect| {
                super::super::dropoff::ring_distance(rect, near) <= FARM_DROPOFF_DISTANCE_SQUARED
            }) || self.steward_controller(*worker) != Some(s.steward)
            {
                continue;
            }
            let Some(building) = self.building(farm) else {
                continue;
            };
            retained.insert(farm);
            if gathering
                && building.is_complete()
                && self.unit(*worker).is_some_and(|u| u.carried.is_none())
            {
                targets.push((farm, *worker, near));
            }
        }
        s.home
            .repair_sites
            .retain(|farm, _| retained.contains(farm));
        if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
            home.repair_sites.retain(|farm, _| retained.contains(farm));
        }
        let idle_builders: Vec<_> = if targets.is_empty() {
            Vec::new()
        } else {
            s.units
                .iter()
                .filter_map(|u| {
                    let live = self.unit(u.id)?;
                    (live.carried.is_none() && self.steward_worker_idle(u.id, s.steward))
                        .then_some((u.id, live.position.tile_floor()))
                })
                .collect()
        };
        // Wait for the helpers already being trained rather than interrupt
        // a productive farmer while its replacement is on the way.
        if idle_builders.is_empty() && s.queued > 0 {
            return;
        }
        targets.sort_unstable_by_key(|&(farm, _, _)| farm);
        let split = s.home.repair_after.map_or(0, |after| {
            targets.partition_point(|&(farm, _, _)| farm <= after)
        });
        for &(farm, worker, near) in targets[split..].iter().chain(&targets[..split]) {
            if !s.complete || !budget.support_available() {
                break;
            }
            s.home.repair_after = Some(farm);
            if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
                home.repair_after = Some(farm);
            }
            let builder = idle_builders
                .iter()
                .min_by_key(|&&(id, at)| (super::super::placement::distance_squared(at, near), id))
                .map_or(worker, |&(id, _)| id);
            if self.steward_mill_for_farm(builder, FarmRepairSite { farm, near }, s, budget, work) {
                self.claim_steward_worker(s.steward, builder, ResourceKind::Food);
                changed.push(builder);
                break;
            }
        }
    }

    pub(super) fn steward_reclaim_farm(
        &mut self,
        worker: EntityId,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> bool {
        let _span = self.steward_span("steward_j_reclaim_farm");
        let Some(unit) = self.unit(worker) else {
            return false;
        };
        let from = unit.position.tile_floor();
        // A completed farm's builder may still be retrying its work spot.
        // Preserve that farmer's claim as well as ordinary gather reservations.
        let mut attended: BTreeSet<_> = self.steward_attendance(s).into_keys().collect();
        attended.extend(
            self.economy.steward_homes[&s.steward]
                .held_jobs
                .values()
                .filter_map(|job| match job.target {
                    super::super::gathering::WorkTarget::Farm(farm) => Some(farm),
                    _ => None,
                }),
        );
        let mut farms: Vec<_> = s
            .buildings
            .iter()
            .filter(|b| {
                b.kind == BuildingKind::Farm
                    && b.is_complete()
                    && b.food_remaining.is_some_and(|n| n > 0)
                    && !attended.contains(&b.id)
                    && self
                        .economy
                        .gatherers
                        .count_target(super::super::gathering::WorkTarget::Farm(b.id))
                        == 0
                    && !self.farm_kept(b.id, worker)
                    && s.avoid
                        .is_none_or(|a| !a.avoid_tile.is_some_and(|t| b.footprint.contains(t)))
                    && s.home.connects(from, b.footprint)
            })
            .map(|b| {
                (
                    super::super::dropoff::ring_distance(b.footprint, from),
                    b.id,
                    b.footprint.min,
                )
            })
            .collect();
        farms.sort_unstable_by_key(|b| (b.0, b.1));
        farms.truncate(8);
        farms.sort_by_key(|b| (self.steward_crosses_water(from, b.2), b.0, b.1));
        for (_, farm, _) in farms {
            if budget.order(
                work,
                Errand::Farm,
                self.issue_farm(s.player, worker, farm).is_ok(),
            ) {
                return true;
            }
        }
        false
    }

    pub(super) fn steward_local_plot(
        &mut self,
        worker: EntityId,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> bool {
        // A shortage rebalance already tried this before looking for forage.
        !s.farm_first
            && self.player_economy(s.player).is_some_and(|p| {
                p.stockpile.wood >= self.building_cost(s.player, BuildingKind::Farm).wood
            })
            && s.buildings.iter().any(|b| b.kind == BuildingKind::Mill)
            && self.steward_food(worker, s, budget, work)
    }

    pub(super) fn steward_food(
        &mut self,
        worker: EntityId,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> bool {
        let _span = self.steward_span("steward_j_food");
        if !s.complete {
            return false;
        }
        if self.saving_for_market(s, BuildingKind::Farm) {
            return false;
        }
        // A temporary avoidance is not a reason to buy a replacement plot.
        // Another worker can reclaim this one; ordinary admission failures on
        // unrelated, unreachable farms still leave local placement available.
        if let Some(farm) = s.avoid.and_then(|a| a.avoid_tile).and_then(|tile| {
            s.buildings.iter().find(|b| {
                b.kind == BuildingKind::Farm
                    && b.is_complete()
                    && b.food_remaining.is_some_and(|food| food > 0)
                    && b.footprint.contains(tile)
            })
        }) && self
            .economy
            .gatherers
            .count_target(super::super::gathering::WorkTarget::Farm(farm.id))
            == 0
            && !s.units.iter().any(|u| {
                self.economy
                    .builders
                    .get(&u.id)
                    .is_some_and(|b| b.building == farm.id)
            })
        {
            return false;
        }
        let Some(unit) = self.unit(worker) else {
            return false;
        };
        if !s.buildings.iter().any(|b| b.kind == BuildingKind::Mill) {
            return self.steward_build_near(
                worker,
                BuildingKind::Mill,
                unit.position.tile_floor(),
                s,
                budget,
                work,
            );
        }
        // A pending Mill must not idle everyone else: completed Town Centers
        // and Mills can already serve new Farms. Only another Mill must wait.
        // An unsuccessful survey has a retry time because a new heading,
        // moving traffic or a cleared site can change the answer without
        // changing the list of offers. Give one worker another attempt.
        if s.offer.is_some_and(|o| s.home.farms_full == Some(o)) {
            if s.home.gaps_after == 0 || self.tick.0 < s.home.gaps_after {
                return false;
            }
            s.home.gaps_after = 0;
            s.home.farms_full = None;
            if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
                home.gaps_after = 0;
                home.farms_full = None;
            }
        }
        let pending_mill = s
            .buildings
            .iter()
            .any(|b| b.kind == BuildingKind::Mill && !b.is_complete());
        let [fw, fd] = self.building_footprint(s.player, BuildingKind::Farm);
        let anchors: Vec<_> = s
            .buildings
            .iter()
            .filter(|b| {
                b.is_complete() && matches!(b.kind, BuildingKind::Mill | BuildingKind::TownCenter)
            })
            .map(|b| (b.id, b.footprint))
            .collect();
        if anchors.is_empty() {
            return false;
        }
        // Search farm cells first. Expansion sites are eligible only once
        // the current Mill finishes, so a pending Mill leaves the entire
        // placement budget available for farms.
        let farm_slots = anchors.len() * 16;
        let mill_slots = if pending_mill { 0 } else { anchors.len() * 8 };
        let total = farm_slots + mill_slots;
        // The build order checks these same requirements. If the
        // civilisation, age, resources or prerequisites rule out the
        // building, checking another hundred plots cannot help.
        // Nor can a worker who first has to deliver its load.
        let orders = |kind| {
            self.check_buildable(s.player, kind, 1).is_ok()
                && !self.steward_protects_builder_load(worker, kind)
        };
        let can_farm = orders(BuildingKind::Farm);
        let can_mill = !pending_mill && orders(BuildingKind::Mill);
        if !can_farm && !can_mill {
            return false;
        }
        // Fresh searches begin at the nearest drop-off. Saved indices always
        // refer to the stable entity-ordered list, including a saved zero.
        let start = s.home.farm_after.map_or_else(
            || {
                anchors
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, (id, rect))| {
                        (
                            super::super::dropoff::ring_distance(*rect, unit.position.tile_floor()),
                            *id,
                        )
                    })
                    .map_or(0, |(index, _)| index * 16)
            },
            |saved| saved % total,
        );
        // A whole failed round returns to the starting cursor, so it is
        // published once, on the way out. What only wood keeps from being
        // built does not close the search.
        let mut closed = can_farm;
        let mut next = start;
        let mut placed = false;
        for step in 0..total {
            budget.site(work);
            let candidate = (start + step) % total;
            if !(if candidate < farm_slots {
                can_farm
            } else {
                can_mill
            }) {
                continue;
            }
            let (kind, tile) = if candidate < farm_slots {
                let rect = anchors[candidate / 16].1;
                // Farm cells tile the anchor's ring at the farm's own pitch.
                let columns = ring_cells(rect.width(), fw) + 2;
                let rows = ring_cells(rect.height(), fd) + 2;
                let slot = (candidate % 16) as i32;
                let (x, y) = (slot % columns, slot / columns);
                if y >= rows || (x > 0 && x < columns - 1 && y > 0 && y < rows - 1) {
                    continue;
                }
                (
                    BuildingKind::Farm,
                    TileCoord::new(
                        rect.min.x - ring_margin(rect.width(), fw) + (x - 1) * fw,
                        rect.min.y - ring_margin(rect.height(), fd) + (y - 1) * fd,
                    ),
                )
            } else {
                let offset = candidate - farm_slots;
                let rect = anchors[offset / 8].1;
                // One farm-sized gap beyond the farm ring on each axis.
                let dx = ring_cells(rect.width(), fw) * fw + 2 * fw;
                let dy = ring_cells(rect.height(), fd) * fd + 2 * fd;
                let (x, y) = [
                    (dx, 0),
                    (0, dy),
                    (-dx, 0),
                    (0, -dy),
                    (dx, dy),
                    (-dx, dy),
                    (dx, -dy),
                    (-dx, -dy),
                ][offset % 8];
                // The new Mill stands in the middle of a cell of the same grid.
                let [mw, md] = self.building_footprint(s.player, BuildingKind::Mill);
                (
                    BuildingKind::Mill,
                    TileCoord::new(
                        rect.min.x - ring_margin(rect.width(), fw) + ring_margin(mw, fw) + x,
                        rect.min.y - ring_margin(rect.height(), fd) + ring_margin(md, fd) + y,
                    ),
                )
            };
            // Continue from the next slot on the next job. Restarting after
            // every success makes newly idle villagers revisit occupied plots.
            match self.steward_farm_site(worker, kind, tile, s, budget, work) {
                FarmSite::Placed => {
                    next = (candidate + 1) % total;
                    placed = true;
                    break;
                }
                site => closed &= site.closes_search(),
            }
        }
        s.home.farm_after = Some(next);
        if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
            home.farm_after = Some(next);
        }
        if placed {
            return true;
        }
        // A forest edge, road or old mill can cut across all the regular
        // slots with room for a field just one tile away. Fill those gaps
        // before closing the town to further farm orders. A Mill that is
        // still going up brings regular plots of its own: wait for those.
        if !pending_mill && self.tick.0 >= s.home.gaps_after && can_farm {
            let from = unit.position.tile_floor();
            let mut nearby = anchors;
            nearby.sort_unstable_by_key(|&(id, rect)| {
                (super::super::dropoff::ring_distance(rect, from), id)
            });
            for (_, rect) in nearby {
                if self.fit_farm(worker, rect, s, budget, work) {
                    self.route_metrics.fitted_farms += 1;
                    return true;
                }
            }
            // The broad search just checked every depot. A delivery
            // changes the offer, but does not open a field. Give workers
            // time to move away and trees to fall before surveying again.
            // Successful orders and the ordinary rings above do not wait.
            let hz = u64::from(self.config.tick_hz).max(1);
            let delay = 15 * hz + u64::from(s.steward.0) % (5 * hz);
            let retry = self.tick.0.saturating_add(delay);
            s.home.gaps_after = retry;
            if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
                home.gaps_after = retry;
            }
        }
        // Every slot failed for a lasting reason: the next search waits for the domain to
        // change. A slot that only a passing unit or an empty budget refused is tried again.
        if closed {
            s.home.farms_full = s.offer;
            if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
                home.farms_full = s.offer;
            }
        }
        false
    }
}

/// What one slot of the farm search came to.
pub(in crate::game_world) enum FarmSite {
    Placed,
    /// Legal, but blocked for a moment: a unit stands on it, the order budget ran out or the
    /// stockpile lacks the wood.
    Later,
    /// Illegal until the domain changes.
    Never,
}

impl FarmSite {
    /// Whether this slot's failure may stand for the whole search (`farms_full`).
    pub(in crate::game_world) fn closes_search(&self) -> bool {
        matches!(self, Self::Never)
    }
}
