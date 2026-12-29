//! A standing offer at an unwatched town is a real available job.
//! The regular visit still handles discovery, training, reassignment
//! and new construction. A failed hire brings that visit forward.
use super::super::construction::CAMP_DISTANCE_SQUARED;
use super::*;
use crate::game_world::economy::dropoff::ring_distance;
use crate::game_world::economy::gathering::WorkTarget;
use crate::{STEWARD_RULES, TileVisibility};
use aoe_core::TileRect;
use aoe_map::{ObjectKind, ResourceKind};

impl GameWorld {
    pub(in crate::game_world) fn excluded_from_hiring(&self, worker: EntityId) -> bool {
        self.economy.stewards.manual.contains(&worker)
    }

    pub(super) fn town_hires(
        &mut self,
        id: EntityId,
        work: &mut StewardWork,
        changed: &mut Vec<EntityId>,
    ) -> bool {
        let home = &self.economy.steward_homes[&id];
        let now = self.tick.0;
        if now >= home.council_at
            || self.wood_has_come(home)
            || self.market_due(home)
            || !home.census_done
            || home.walk_recheck
            || !home.building_scan.swept
            || home.walking.is_some()
            || home.workers.len() > home.cap()
            || self.economy.no_trips
            || self.vision.human_seats.is_empty()
            || self.vision.human_seats.contains(&home.player)
        {
            return false;
        }
        let center = home.center.tile_floor();
        let r = STEWARD_RULES.radius_tiles;
        if self.watched_rect(TileRect::from_xywh(
            center.x - r,
            center.y - r,
            r * 2 + 1,
            r * 2 + 1,
        )) {
            return false;
        }
        // A stopped ship and a full cargo have their own job logic.
        let mut idle = Vec::new();
        for &worker in &home.members {
            if self.economy.gatherers.contains_key(&worker)
                || self.economy.builders.contains_key(&worker)
                || home
                    .unemployed
                    .get(&worker)
                    .is_some_and(|u| u.retry_at > now)
            {
                continue;
            }
            let Some(unit) = self.unit(worker) else {
                continue;
            };
            if unit.hp == 0 || unit.moving || unit.planning || self.embarked(worker) {
                continue;
            }
            if unit.kind != UnitKind::Villager
                || unit.carried.is_some()
                || home.held_jobs.contains_key(&worker)
                || self.excluded_from_hiring(worker)
            {
                return false;
            }
            if self.steward_worker_idle(worker, id) {
                idle.push(worker);
            }
        }
        let player = home.player;
        let orders = work.orders;
        self.economy.stewards.ordering = Some(id);
        self.economy.stewards.visiting = Some((id, player));
        let mut no_way = crate::game_world::NoWay::new();
        let hired = idle.into_iter().all(|worker| {
            let Some(kind) = self.standing_offer(id, worker, work, &mut no_way) else {
                return false;
            };
            self.claim_steward_worker(id, worker, kind);
            self.economy.stewards.relocated.remove(&worker);
            if let Some(h) = self.economy.steward_homes.get_mut(&id) {
                h.unemployed.remove(&worker);
                h.worker_after = Some(worker);
            }
            self.route_metrics.hired_workers += 1;
            changed.push(worker);
            true
        });
        self.economy.stewards.ordering = None;
        self.economy.stewards.visiting = None;
        if hired {
            self.route_metrics.hiring_visits += 1;
            let home = &self.economy.steward_homes[&id];
            let (audit, wood_for) = (home.council_at, home.wood_for);
            self.adjourn_town(id, audit, wood_for);
            if orders < work.orders {
                // The next census will include changes in garrisons.
                let h = &self.economy.steward_homes[&id];
                let residents = usize::from(h.status.residents).max(h.workers.len());
                self.steward_publish_status(id, residents, h.status.wait);
                self.publish_prefect_report(id, (work.orders - orders) as u64);
            }
        }
        hired
    }

    fn standing_offer(
        &mut self,
        id: EntityId,
        worker: EntityId,
        work: &mut StewardWork,
        no_way: &mut crate::game_world::NoWay,
    ) -> Option<ResourceKind> {
        let home = &self.economy.steward_homes[&id];
        let player = home.player;
        if !home.workers.contains(&worker) && home.workers.len() >= home.cap() {
            return None;
        }
        let at = self.unit(worker)?.position.tile_floor();
        let kind = self
            .steward_priority(player, home.settings.weights)?
            .kinds()[0];
        let avoided = home.stalls.get(&worker);
        if avoided.is_some_and(|a| a.avoid_kind == Some(kind)) {
            return None;
        }
        let mut jobs = Vec::new();
        let mut dropoffs = Vec::new();
        for &site in &home.building_scan.known {
            let Some(b) = self.economy.buildings.get(&site) else {
                continue;
            };
            if b.player != player || !b.is_complete() {
                continue;
            }
            if b.kind != BuildingKind::Dock && b.kind.accepts(kind) {
                dropoffs.push(b.footprint);
            }
            if kind == ResourceKind::Food
                && b.kind == BuildingKind::Farm
                && self
                    .economy
                    .gatherers
                    .occupied(WorkTarget::Farm(site), worker)
                    == 0
                && !self.farm_kept(site, worker)
                && b.food_remaining.is_some_and(|left| left > 0)
                && avoided.is_none_or(|a| a.avoid_tile != Some(b.footprint.min))
            {
                let t = b.footprint.min;
                jobs.push((t.x.abs_diff(at.x) + t.y.abs_diff(at.y), site));
            }
        }
        if dropoffs.is_empty() {
            return None;
        }
        let mut nodes = home.resources.candidates[kind as usize]
            .iter()
            .copied()
            .filter(|n| {
                !matches!(n.object, ObjectKind::DeepFish | ObjectKind::ShoreFish)
                    && avoided.is_none_or(|a| a.avoid_tile != Some(n.tile))
                    // A long haul needs the full visit's local search and
                    // construction options. A miss here opens it immediately.
                    && dropoffs.iter().any(|&rect| ring_distance(rect, n.tile) <= CAMP_DISTANCE_SQUARED)
                    && (self.realm_knows_map(player)
                        || self.visibility(player, n.tile) != TileVisibility::Unexplored)
                    && WorldPosition::from_tile_center(n.tile).is_ok_and(|at| home.owns(at))
                    && self.known_work_slot(n.id, n.kind, worker)
            })
            .collect::<Vec<_>>();
        jobs.sort_unstable();
        for (_, site) in jobs {
            if work.order(Errand::Farm, self.issue_farm(player, worker, site).is_ok()) {
                return Some(kind);
            }
        }
        nodes.sort_unstable_by_key(|n| (n.tile.x.abs_diff(at.x) + n.tile.y.abs_diff(at.y), n.id));
        for n in nodes {
            if self.walking_resource_refused_noted(worker, n.tile, no_way) {
                self.route_metrics.unsent_gathers += 1;
                continue;
            }
            if work.order(
                Errand::Gather,
                self.issue_gather(player, worker, n.id).is_ok(),
            ) {
                return Some(kind);
            }
        }
        None
    }
}
