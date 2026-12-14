use super::{STEWARD_RULES, StewardWork, rules::Budget, snapshot::Snapshot};
use crate::{BuildingKind, GameWorld};
use aoe_core::{EntityId, TileCoord, TileRect};
use aoe_map::LandBucket;

pub(super) const FARM_DROPOFF_DISTANCE_SQUARED: u64 = 36;
/// Free population space a realm keeps ahead of its demand, plus this much
/// per production building and per Town Center beyond the first.
const HOUSE_MARGIN: usize = 2;
const HOUSE_MARGIN_PER_PRODUCER: usize = 0;
const HOUSE_MARGIN_PER_EXTRA_CENTER: usize = 0;
/// Builders on each new house: three once the cap blocks growth, else two.
const HOUSE_TEAM: usize = 1;
const HOUSE_TEAM_BLOCKED: usize = 1;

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
                && super::super::dropoff::ring_distance(b.footprint, near) <= 64
                && self.steward_site_walkable(worker, b.footprint, s)
            {
                budget.order(work);
                if self.issue_construct(s.player, &[worker], b.id).is_ok() {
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
        let cost = kind.rules().cost;
        if self.player_economy(s.player).is_none_or(|p| {
            let a = p.stockpile;
            a.food < cost.food || a.wood < cost.wood || a.gold < cost.gold || a.stone < cost.stone
        }) {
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
                        <= max_dropoff_distance.unwrap_or(64)
                    && (!recover_delivery
                        || (!b.is_complete()
                            && self.economy.builders.assigned_count(b.id) != 0
                            && self.steward_depot_reachable(worker, b.footprint, s)))
            })
        {
            return false;
        }
        let start = match cursor {
            SiteCursor::Shared => s.home.site_after,
            SiteCursor::Farm(farm) => s.home.repair_sites.get(&farm).copied().unwrap_or(0),
        };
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
            self.steward_site_cursor(s, cursor, (candidate + 1) % 64);
            let tile = TileCoord::new(near.x + dx, near.y + dy);
            let rect = TileRect::from_xywh(tile.x, tile.y, side, kind.rules().depth);
            if max_dropoff_distance.is_some_and(|limit| {
                super::super::dropoff::ring_distance(rect, near) > limit
            }) || !s.home.covers(rect, 0)
                || self.validate_explored_footprint(s.player, rect).is_err()
                || self.validate_building_placement(s.player, kind, tile).is_err()
                // The AI never builds on top of its own people.
                || self.rect_has_unit(rect)
                || !self.steward_site_walkable(worker, rect, s)
            {
                continue;
            }
            budget.order(work);
            if let Ok(id) = self.issue_build(s.player, &[worker], kind, tile, false) {
                self.steward_site_cursor(s, cursor, 0);
                if let Some(b) = self.building(id) {
                    s.buildings.push(b.into_owned());
                }
                return true;
            }
        }
        false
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

    /// The builder can walk to the site without leaving the territory.
    pub(super) fn steward_site_walkable(
        &self,
        worker: EntityId,
        rect: TileRect,
        s: &Snapshot,
    ) -> bool {
        self.unit(worker)
            .is_none_or(|u| s.home.connects(u.position.tile_floor(), rect))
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
    /// Houses the realm still has to start: the housing its people, its queues
    /// and the units its production buildings are about to ask for need, less
    /// the space it has and the houses already going up (in any domain). The
    /// margin is the old AI's: a base, more per production building and per
    /// extra Town Center, so a big realm builds ahead of its demand.
    pub(super) fn steward_houses_short(&self, s: &Snapshot) -> usize {
        let Some(p) = self.player_economy(s.player) else {
            return 0;
        };
        let support = usize::from(self.housing_support(s.player, BuildingKind::House));
        if !s.complete || support == 0 {
            return 0;
        }
        let count = |kind| {
            self.economy
                .dropoffs
                .get(&(s.player, kind))
                .map_or(0, Vec::len)
        };
        let producers: usize = super::super::buildings::BUILDING_RULES
            .iter()
            .filter(|r| r.kind != BuildingKind::TownCenter && !r.trainable.is_empty())
            .map(|r| count(r.kind))
            .sum();
        let margin = HOUSE_MARGIN
            + HOUSE_MARGIN_PER_PRODUCER * producers
            + HOUSE_MARGIN_PER_EXTRA_CENTER * count(BuildingKind::TownCenter).saturating_sub(1);
        let need = p.population_used as usize + s.global_queued + margin;
        if need <= p.population_cap as usize {
            return 0;
        }
        let rising = self
            .economy
            .dropoffs
            .get(&(s.player, BuildingKind::House))
            .into_iter()
            .flatten()
            .filter(|id| {
                self.economy
                    .buildings
                    .get(id)
                    .is_some_and(|b| !b.is_complete())
            })
            .count();
        (need - p.population_cap as usize)
            .saturating_sub(rising * support)
            .div_ceil(support)
    }

    /// Houses must not wait for an idle villager: when the realm's housing
    /// falls short, every house it lacks is started now, each by the first
    /// managed workers without a load (a team of three at the cap, else two).
    pub(super) fn steward_house_for_busy(
        &mut self,
        s: &mut Snapshot,
        budget: &mut Budget,
        work: &mut StewardWork,
        changed: &mut Vec<EntityId>,
    ) {
        let short = self.steward_houses_short(s);
        let Some(p) = self.player_economy(s.player) else {
            return;
        };
        if short == 0 {
            return;
        }
        let team = if p.population_used as usize + s.global_queued >= p.population_cap as usize {
            HOUSE_TEAM_BLOCKED
        } else {
            HOUSE_TEAM
        };
        let mut crew = self.economy.steward_homes[&s.steward]
            .workers
            .iter()
            .filter_map(|w| self.unit(*w))
            .filter(|u| {
                u.carried.is_none()
                    && u.hp > 0
                    && !self.embarked(u.id)
                    && !self.economy.builders.contains_key(&u.id)
            })
            .map(|u| u.id)
            .take(short * team)
            .collect::<Vec<_>>()
            .into_iter();
        for _ in 0..short {
            let Some(worker) = crew.next() else {
                return;
            };
            let Some(at) = self.unit(worker).map(|u| u.position.tile_floor()) else {
                continue;
            };
            if !self.steward_build_near(worker, BuildingKind::House, at, s, budget, work) {
                return;
            }
            self.claim_steward_worker(s.steward, worker, aoe_map::ResourceKind::Wood);
            changed.push(worker);
            let Some(house) = s.buildings.last().map(|b| b.id) else {
                continue;
            };
            for helper in crew.by_ref().take(team - 1) {
                if budget.order(work) && self.issue_construct(s.player, &[helper], house).is_ok() {
                    self.claim_steward_worker(s.steward, helper, aoe_map::ResourceKind::Wood);
                    changed.push(helper);
                }
            }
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
            |node| super::super::dropoff::ring_distance(old.footprint, node.tile) <= 64,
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
        if budget.order(work) && self.issue_delete(s.player, &[id]).is_ok() {
            s.buildings.retain(|b| b.id != id);
        }
    }
}
