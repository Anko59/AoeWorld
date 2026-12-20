//! Reuse every paid-for plot, then tile farms around nearby food drop-offs.
use super::{
    StewardWork,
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
            budget.order(work);
            if self.issue_farm(s.player, worker, farm).is_ok() {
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
            && self
                .player_economy(s.player)
                .is_some_and(|p| p.stockpile.wood >= BuildingKind::Farm.rules().cost.wood)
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
        let pending_mill = s
            .buildings
            .iter()
            .any(|b| b.kind == BuildingKind::Mill && !b.is_complete());
        let farm = BuildingKind::Farm.rules();
        let anchors: Vec<_> = s
            .buildings
            .iter()
            .filter(|b| {
                b.is_complete() && matches!(b.kind, BuildingKind::Mill | BuildingKind::TownCenter)
            })
            .map(|b| (b.id, b.footprint))
            .collect();
        if anchors.is_empty() || s.offer.is_some_and(|o| s.home.farms_full == Some(o)) {
            return false;
        }
        // Search farm cells first. Expansion sites are eligible only once
        // the current Mill finishes, so a pending Mill leaves the entire
        // placement budget available for farms.
        let farm_slots = anchors.len() * 16;
        let mill_slots = if pending_mill { 0 } else { anchors.len() * 8 };
        let total = farm_slots + mill_slots;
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
        let mut closed = true;
        for step in 0..total {
            budget.site(work);
            let candidate = (start + step) % total;
            s.home.farm_after = Some((candidate + 1) % total);
            if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
                home.farm_after = s.home.farm_after;
            }
            let (kind, tile) = if candidate < farm_slots {
                let rect = anchors[candidate / 16].1;
                // Farm cells tile the anchor's ring at the farm's own pitch.
                let (fw, fd) = (farm.side, farm.depth);
                let columns = ring_cells(rect.width(), fw) + 2;
                let rows = ring_cells(rect.height(), fd) + 2;
                let slot = (candidate % 16) as i32;
                let (x, y) = (slot % columns, slot / columns);
                if y >= rows || (x > 0 && x < columns - 1 && y > 0 && y < rows - 1) {
                    continue;
                }
                (
                    BuildingKind::Farm,
                    TileCoord::new(rect.min.x + (x - 1) * fw, rect.min.y + (y - 1) * fd),
                )
            } else {
                let offset = candidate - farm_slots;
                let rect = anchors[offset / 8].1;
                // One farm-sized gap beyond the farm ring on each axis.
                let dx = ring_cells(rect.width(), farm.side) * farm.side + 2 * farm.side;
                let dy = ring_cells(rect.height(), farm.depth) * farm.depth + 2 * farm.depth;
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
                (
                    BuildingKind::Mill,
                    TileCoord::new(rect.min.x + x, rect.min.y + y),
                )
            };
            // Continue from the next slot on the next job. Restarting after
            // every success makes newly idle villagers revisit occupied plots.
            match self.steward_farm_site(worker, kind, tile, s, budget, work) {
                FarmSite::Placed => return true,
                site => closed &= site.closes_search(),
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

    fn steward_farm_site(
        &mut self,
        worker: EntityId,
        kind: BuildingKind,
        tile: TileCoord,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> FarmSite {
        let rules = kind.rules();
        if self
            .player_economy(s.player)
            .is_none_or(|p| p.stockpile.wood < rules.cost.wood)
        {
            return FarmSite::Later;
        }
        let rect = TileRect::from_xywh(tile.x, tile.y, rules.side, rules.depth);
        // A slot under a known Farm, Mill or drop-off is refused by placement
        // anyway: skip it before the terrain and occupancy checks.
        let overlaps = |o: TileRect| {
            o.min.x < rect.max.x
                && rect.min.x < o.max.x
                && o.min.y < rect.max.y
                && rect.min.y < o.max.y
        };
        if s.buildings.iter().any(|b| overlaps(b.footprint))
            || !s.home.covers(rect, 0)
            || self.validate_explored_footprint(s.player, rect).is_err()
            || self
                .validate_building_placement(s.player, kind, tile)
                .is_err()
            || !self.steward_site_walkable(worker, rect, s)
        {
            return FarmSite::Never;
        }
        // A legal slot a unit stands on, or one the order budget cannot reach this pass,
        // is free again soon: it must not close the search until the domain changes.
        if self.rect_has_unit(rect) || !budget.order(work) {
            return FarmSite::Later;
        }
        if let Ok(id) = self.issue_build(s.player, &[worker], kind, tile, false) {
            if let Some(building) = self.building(id) {
                s.buildings.push(building.into_owned());
            }
            return FarmSite::Placed;
        }
        FarmSite::Never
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
