use super::{Errand, STEWARD_RULES, StewardWork, rules::Budget, snapshot::Snapshot};
use crate::{BuildingKind, EconomyError, GameWorld};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect};
use aoe_map::LandBucket;

pub(super) use aoe_core::FIELD_DELIVERY_SQUARED as FARM_DROPOFF_DISTANCE_SQUARED;
/// Beyond this haul the ordinary job search considers a closer camp.
pub(super) const CAMP_DISTANCE_SQUARED: u64 = 8 * 8;

struct PlacementSpec {
    kind: BuildingKind,
    near: TileCoord,
    max_dropoff_distance: Option<u64>,
    cursor: SiteCursor,
    recover_delivery: bool,
}

#[derive(Clone, Copy)]
enum SiteCursor {
    Shared,
    Farm(EntityId),
}

pub(super) struct FarmRepairSite {
    pub farm: EntityId,
    pub near: TileCoord,
}

impl GameWorld {
    /// An automatic building order must leave a managed worker's load alone
    /// unless its own Steward is providing a depot for a stalled delivery.
    pub(in super::super) fn steward_protects_builder_load(
        &self,
        worker: EntityId,
        target: BuildingKind,
    ) -> bool {
        if !self.economy.stewards.automatic {
            return false;
        }
        let Some(unit) = self.unit(worker) else {
            return false;
        };
        let Some((steward, load)) = self.steward_controller(worker).zip(unit.carried) else {
            return false;
        };
        let recovering = self.economy.stewards.ordering == Some(steward)
            && !unit.moving
            && !unit.planning
            && matches!(unit.task, crate::UnitTask::Idle | crate::UnitTask::Carrying)
            && matches!(
                target,
                BuildingKind::Mill | BuildingKind::LumberCamp | BuildingKind::MiningCamp
            )
            && target.accepts(load.kind)
            && self
                .economy
                .gatherers
                .get(&worker)
                .is_none_or(|task| task.phase == super::super::GatherPhase::WaitingDropoff);
        !recovering
    }

    /// Fixed-size local rings, no map-wide site searches. Ordinary placement,
    /// fog, costs, path budgets and construction time remain authoritative.
    pub(super) fn steward_build_near(
        &mut self,
        worker: EntityId,
        kind: BuildingKind,
        near: TileCoord,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> bool {
        self.steward_build_local(
            worker,
            PlacementSpec {
                kind,
                near,
                max_dropoff_distance: None,
                cursor: SiteCursor::Shared,
                recover_delivery: false,
            },
            s,
            budget,
            work,
        )
    }

    /// A stalled delivery needs a depot on the worker's side of the
    /// obstruction. Continue a vacant nearby foundation before buying one.
    pub(super) fn steward_recover_depot(
        &mut self,
        worker: EntityId,
        kind: BuildingKind,
        near: TileCoord,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> bool {
        for b in &s.buildings {
            if b.kind == kind
                && !b.is_complete()
                && self.economy.builders.assigned_count(b.id) == 0
                && super::super::dropoff::ring_distance(b.footprint, near) <= CAMP_DISTANCE_SQUARED
                && self.steward_can_walk(worker, b.footprint, &s.home, &mut s.no_way)
            {
                let sent = self.issue_construct(s.player, &[worker], b.id);
                if budget.order(work, Errand::Construct, sent.is_ok()) {
                    return true;
                }
            }
        }
        self.steward_build_local(
            worker,
            PlacementSpec {
                kind,
                near,
                max_dropoff_distance: None,
                cursor: SiteCursor::Shared,
                recover_delivery: true,
            },
            s,
            budget,
            work,
        )
    }

    pub(super) fn steward_mill_for_farm(
        &mut self,
        worker: EntityId,
        repair: FarmRepairSite,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> bool {
        self.steward_build_local(
            worker,
            PlacementSpec {
                kind: BuildingKind::Mill,
                near: repair.near,
                max_dropoff_distance: Some(FARM_DROPOFF_DISTANCE_SQUARED),
                cursor: SiteCursor::Farm(repair.farm),
                recover_delivery: false,
            },
            s,
            budget,
            work,
        )
    }

    /// Avoid spending the first few timber loads on surplus food or
    /// ore when a Feudal realm can already pay for Castle. A Market can
    /// exchange those reserves for wood and counts toward advancement.
    pub(super) fn saving_for_market(&self, s: &Snapshot, purchase: BuildingKind) -> bool {
        self.realm_knows_map(s.player)
            && self.player_economy(s.player).is_some_and(|p| {
                let stock = p.manager_stock();
                let cost = crate::TECH_RULES[crate::Tech::CastleAge as usize].cost;
                p.age == crate::Age::Feudal
                    && stock.food >= cost.food
                    && stock.gold >= cost.gold
                    && stock.wood
                        < self.building_cost(s.player, BuildingKind::Market).wood
                            + self.building_cost(s.player, purchase).wood
            })
            && !s.buildings.iter().any(|b| b.kind == BuildingKind::Market)
    }

    fn steward_build_local(
        &mut self,
        worker: EntityId,
        site: PlacementSpec,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) -> bool {
        let _span = self.steward_span("steward_j_build_local");
        let PlacementSpec {
            kind,
            near,
            max_dropoff_distance,
            cursor,
            recover_delivery,
        } = site;
        if !s.complete {
            return false;
        }
        if kind == BuildingKind::MiningCamp && self.saving_for_market(s, kind) {
            return false;
        }
        // The order asks both itself, and refuses every place for them.
        let refusal = self.check_buildable(s.player, kind, 1).err();
        if refusal.is_some_and(|refusal| refusal != EconomyError::InsufficientResources)
            || self.steward_protects_builder_load(worker, kind)
        {
            return false;
        }
        let side = kind.rules().side;
        // Cargo recovery already offered vacant foundations through ordinary
        // construction. Only an attended camp in reach can still serve it.
        if kind != BuildingKind::Farm
            && kind != BuildingKind::House
            && s.buildings.iter().any(|b| {
                b.kind == kind
                    && super::super::dropoff::ring_distance(b.footprint, near)
                        <= max_dropoff_distance.unwrap_or(CAMP_DISTANCE_SQUARED)
                    && (!recover_delivery
                        || (!b.is_complete()
                            && self.economy.builders.assigned_count(b.id) != 0
                            && self.steward_depot_reachable(worker, b.footprint, s)))
            })
        {
            return false;
        }
        if !self.steward_can_fund(s.player, kind, budget) {
            return false;
        }
        let start = match cursor {
            SiteCursor::Shared => s.home.site_after,
            SiteCursor::Farm(farm) => s.home.repair_sites.get(&farm).copied().unwrap_or(0),
        };
        let dry = !kind.is_barrier()
            && kind != BuildingKind::FishTrap
            && !crate::civilisation::Catalogue(self.civilisation_rules(s.player))
                .building(kind)
                .is_some_and(|row| row.shoreline);
        for step in 0..64 {
            let candidate = (start + step) % 64;
            let radius = (candidate / 8) as i32 + 1;
            let offsets = [
                (radius, 0),
                (0, radius),
                (-radius - side, 0),
                (0, -radius - side),
                (radius, radius),
                (-radius - side, radius),
                (radius, -radius - side),
                (-radius - side, -radius - side),
            ];
            let (dx, dy) = offsets[candidate % 8];
            budget.site(work);
            let tile = TileCoord::new(near.x + dx, near.y + dy);
            let rect = TileRect::from_xywh(tile.x, tile.y, side, kind.rules().depth);
            if max_dropoff_distance.is_some_and(|limit| {
                super::super::dropoff::ring_distance(rect, near) > limit
            }) || !s.home.covers(rect, 0)
                // A dry foundation must pass the origin tile. Reject an
                // occupied site before walking the whole street around it.
                || (dry && (self.building_at_for(s.player, tile).is_some() || !self.cached_tile_passable(tile)))
                || self.closes_street(s.player, kind, rect)
                || self.validate_explored_footprint(s.player, rect).is_err()
                || self.validate_building_placement(s.player, kind, tile).is_err()
                // The AI never builds on top of its own people.
                || self.rect_has_unit(rect)
                || !self.steward_can_walk(worker, rect, &s.home, &mut s.no_way)
            {
                continue;
            }
            self.steward_site_cursor(s, cursor, (candidate + 1) % 64);
            let placed = self.issue_build(s.player, &[worker], kind, tile, false);
            work.founded(&placed);
            budget.order(work, Errand::Build, placed.is_ok());
            if let Ok(id) = placed {
                self.steward_site_cursor(s, cursor, 0);
                if let Some(b) = self.building(id) {
                    s.buildings.push(b.into_owned());
                }
                return true;
            }
        }
        // Completing a full ring brings the cursor back to its start.
        self.steward_site_cursor(s, cursor, start);
        false
    }

    /// Whether the store pays for a building the town wants now. If not, the
    /// wood brings the next visit when it comes.
    pub(super) fn steward_can_fund(
        &mut self,
        player: PlayerId,
        kind: BuildingKind,
        budget: &mut Budget,
    ) -> bool {
        let cost = self.building_cost(player, kind);
        if self.check_manager_funds(player, cost).is_ok() {
            return true;
        }
        if self
            .player_economy(player)
            .is_some_and(|p| p.manager_stock().wood < cost.wood)
        {
            budget.lacks_wood(cost.wood);
        }
        false
    }

    /// The wood a building of this unseen town waited for is in store.
    pub(super) fn wood_has_come(&self, home: &super::Home) -> bool {
        let stored = self
            .player_economy(home.player)
            .map(|p| p.manager_stock().wood);
        home.wood_for
            .is_some_and(|cost| stored.is_some_and(|wood| wood >= cost))
    }

    fn steward_depot_reachable(&self, worker: EntityId, depot: TileRect, s: &Snapshot) -> bool {
        let Some(unit) = self.unit(worker) else {
            return false;
        };
        let Some(bucket) = LandBucket::for_radius(unit.kind.collision_radius()) else {
            return false;
        };
        let from = self.route_origin(unit.kind, unit.position).tile_floor();
        let contacts: Vec<_> = super::super::placement::perimeter(depot)
            .into_iter()
            .filter(|&tile| self.tile_passable(tile) && s.home.connects_contact(from, tile))
            .collect();
        !contacts.is_empty()
            && self
                .land_reachable_each(s.player, bucket, from, &contacts)
                .is_ok_and(|reachable| reachable.contains(&true))
    }

    fn steward_site_cursor(&mut self, s: &mut Snapshot, cursor: SiteCursor, next: usize) {
        match cursor {
            SiteCursor::Shared => {
                s.home.site_after = next;
                if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
                    home.site_after = next;
                }
            }
            SiteCursor::Farm(farm) => {
                s.home.repair_sites.insert(farm, next);
                if let Some(home) = self.economy.steward_homes.get_mut(&s.steward) {
                    home.repair_sites.insert(farm, next);
                }
            }
        }
    }
    /// Houses must not wait for an idle villager: when the population cap
    /// blocks growth, the first managed worker without a load builds one. One
    /// who can walk to the Town Center goes before one who is shut in.
    pub(super) fn steward_house_for_busy(
        &mut self,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
        changed: &mut Vec<EntityId>,
    ) {
        let Some(p) = self.player_economy(s.player) else {
            return;
        };
        if !s.complete
            || p.population_used as usize + s.global_queued + 2 < p.population_cap as usize
            || s.buildings
                .iter()
                .any(|b| b.kind == BuildingKind::House && !b.is_complete())
        {
            return;
        }
        let free: Vec<_> = self.economy.steward_homes[&s.steward]
            .workers
            .iter()
            .filter_map(|w| self.unit(*w))
            .filter(|u| u.carried.is_none() && u.hp > 0 && !self.embarked(u.id))
            .map(|u| (u.id, u.position.tile_floor()))
            .collect();
        let center = s.home.town_center.and_then(|id| self.building(id));
        let center = center.map(|b| b.footprint);
        let Some(&(worker, at)) = free
            .iter()
            .find(|(id, _)| {
                center.is_none_or(|c| self.steward_can_walk(*id, c, &s.home, &mut s.no_way))
            })
            .or(free.first())
        else {
            return;
        };
        if self.steward_build_near(worker, BuildingKind::House, at, s, budget, work) {
            self.claim_steward_worker(s.steward, worker, aoe_map::ResourceKind::Wood);
            changed.push(worker);
        }
    }
    /// One retired camp per admitted pass. Keep research, returning loads,
    /// useful nearby wood and the newest completed camp in each domain.
    pub(super) fn steward_retire_lumber_camp(
        &mut self,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
    ) {
        if !s.complete || !budget.support_available() {
            return;
        }
        let camps: Vec<_> = s
            .buildings
            .iter()
            .filter(|b| b.kind == BuildingKind::LumberCamp && b.is_complete())
            .collect();
        let candidates: Vec<_> = camps
            .iter()
            .filter(|b| {
                b.production_queue.is_empty()
                    && camps.iter().any(|new| {
                        new.id > b.id
                            && s.home.connects(
                                TileCoord::new(b.footprint.min.x - 1, b.footprint.min.y),
                                new.footprint,
                            )
                    })
            })
            .copied()
            .collect();
        if candidates.is_empty() {
            return;
        }
        let index = (self.tick.0 / self.config.ticks(STEWARD_RULES.period_ticks)) as usize
            % candidates.len();
        let old = candidates[index];
        budget.search(work);
        let mut searched = super::super::gathering::ResourceSearchWork::default();
        let nearby = self.nearest_resource_matching_counted(
            old.footprint.min,
            aoe_map::ResourceKind::Wood,
            10,
            None,
            |node| {
                super::super::dropoff::ring_distance(old.footprint, node.tile)
                    <= CAMP_DISTANCE_SQUARED
            },
            &mut searched,
        );
        budget.queried_nodes(work, searched.nodes);
        if nearby.is_some()
            || s.units.iter().any(|unit| {
                self.economy.gatherers.get(&unit.id).is_some_and(|job| {
                    job.kind == aoe_map::ResourceKind::Wood
                        && (job.dropoff == Some(old.id)
                            || self.nearest_dropoff(s.player, job.tile, job.kind) == Some(old.id))
                })
            })
        {
            return;
        }
        let id = old.id;
        if budget.order(
            work,
            Errand::Other,
            self.issue_delete(s.player, &[id]).is_ok(),
        ) {
            s.buildings.retain(|b| b.id != id);
        }
    }
}
