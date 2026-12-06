//! The domain plan, cached on the domain and rebuilt only every
//! `REPLAN_TICKS`, on an age change or when it is empty: towers by the
//! villagers' work points, production behind the castle away from the enemy,
//! the domain wall ring (see `ring`) and trunk roads serving the domain.
use super::*;
use crate::Age;

#[cfg(test)]
#[path = "../../tests/economy/vassal/replan.rs"]
mod replan_tests;
#[cfg(test)]
#[path = "../../tests/economy/vassal/planning/towers.rs"]
mod tower_tests;

/// A planned building. Lower `tier`s are built first.
#[derive(Clone, Copy, Debug)]
pub(super) struct Site {
    pub(super) kind: BuildingKind,
    /// Top-left tile (a bridge's near bank).
    pub(super) tile: TileCoord,
    /// A gate whose four tiles run along y.
    pub(super) vertical: bool,
    pub(super) tier: u8,
    /// A bridge's far bank.
    pub(super) end: Option<TileCoord>,
}

impl Site {
    pub(super) fn new(kind: BuildingKind, tile: TileCoord, tier: u8) -> Self {
        Self {
            kind,
            tile,
            vertical: false,
            tier,
            end: None,
        }
    }

    pub(super) fn after_bridge(self) -> bool {
        // Reserve the banks and enter the shared queue before the approach roads.
        self.kind != BuildingKind::Bridge
    }
}

/// Fortification tiers after bridge priority: home towers, the threatened
/// wall, roads and production, work-point towers, then the other sides.
pub(super) const TIER_HOME_TOWER: u8 = 0;
pub(super) const TIER_ROAD: u8 = 2;
pub(super) const TIER_PRODUCTION: u8 = 2;
pub(super) const TIER_WORK_TOWER: u8 = 3;
/// One minute at 20 Hz: newly explored ground and new camps join the plan.
/// Every Vassal timer (this, its cadence, refused sites) counts world ticks,
/// not game time: on game time the low-rate demos re-plan four times as
/// often and lay parallel bridges (#894). A slower rate thinks less often.
pub(super) const REPLAN_TICKS: u64 = 1_200;
/// A refused site is re-planned around within ten seconds.
pub(super) const REFUSED_REPLAN_TICKS: u64 = 200;

impl GameWorld {
    /// The cached plan of domain `id`, rebuilt when stale.
    pub(super) fn vassal_plan(&mut self, id: EntityId) -> Vec<Site> {
        let Some(d) = self.economy.vassals.domains.get(&id) else {
            return Vec::new();
        };
        let age = self.player_economy(d.player).map_or(Age::Dark, |p| p.age);
        let requested = d.replan_at.is_some_and(|at| self.tick.0 >= at);
        if !requested
            && (d.pending.is_some()
                || (!d.plan.is_empty()
                    && d.plan_age == age
                    && self.tick.0.saturating_sub(d.planned) < REPLAN_TICKS))
        {
            return d.plan.clone();
        }
        let mut plan = sites(
            self,
            d.center,
            d.player,
            age,
            &d.refused,
            d.hot,
            d.status.settings,
        );
        if let Some((at, toward)) = d.border {
            super::ring::fortify_crossing(self, &mut plan, d, age, at, toward);
        }
        let paid = self.paid_vassal_work(id, d.player, d.center);
        // Keep useful roads while a regular refresh searches for replacements.
        // Slider changes discard the old blueprint and retain paid work.
        plan.extend(d.plan.iter().copied().filter(|s| {
            !d.network_dirty && matches!(s.kind, BuildingKind::Road | BuildingKind::Bridge)
        }));
        // Threat and refusal replans update fortifications immediately while
        // an existing road survey or its published network stays available.
        let pending = if d.pending.is_none() && (d.network_dirty || !requested || d.plan.is_empty())
        {
            super::road_job::Planner::new(self, d.center, d.player, &plan, d.status.settings.roads)
        } else {
            None
        };
        if let Some(d) = self.economy.vassals.domains.get_mut(&id) {
            d.plan.clone_from(&plan);
            d.paid = paid;
            d.plan_age = age;
            d.planned = self.tick.0;
            d.replan_at = None;
            d.network_dirty = false;
            if let Some(pending) = pending {
                d.pending = Some(pending);
                self.economy.vassals.planning.insert(id);
            }
        }
        plan
    }
}

impl GameWorld {
    /// Recover paid work whose placement lies outside the new plan. The owner
    /// index is walked only when rebuilding the domain plan.
    fn paid_vassal_work(
        &self,
        domain: EntityId,
        player: PlayerId,
        center: TileCoord,
    ) -> Vec<EntityId> {
        let radius_squared = u64::from(VASSAL_RADIUS.unsigned_abs()).pow(2);
        let province = self.economy.provinces.at(center);
        [
            BuildingKind::PalisadeWall,
            BuildingKind::StoneWall,
            BuildingKind::PalisadeGate,
            BuildingKind::StoneGate,
            BuildingKind::WatchTower,
            BuildingKind::Bridge,
            BuildingKind::Road,
        ]
        .into_iter()
        .filter_map(|kind| self.economy.dropoffs.get(&(player, kind)))
        .flatten()
        .filter_map(|id| self.economy.buildings.get(id))
        .filter(|b| {
            !b.is_complete()
                && b.hp > 0
                && (super::super::placement::distance_squared(center, b.footprint.min)
                    <= radius_squared
                    || self.economy.dispatch.sites.get(&b.id) == Some(&Some(domain)))
                && self.works_building(province, b)
        })
        .map(|b| b.id)
        .collect()
    }
}

impl GameWorld {
    /// Planned roads and bridges: kind, tile and a bridge's far bank.
    #[cfg(test)]
    pub(crate) fn vassal_network(
        &mut self,
        id: EntityId,
    ) -> Vec<(BuildingKind, TileCoord, Option<TileCoord>)> {
        self.finished_vassal_plan(id)
            .into_iter()
            .filter(|s| matches!(s.kind, BuildingKind::Road | BuildingKind::Bridge))
            .map(|s| (s.kind, s.tile, s.end))
            .collect()
    }

    #[cfg(test)]
    pub(crate) fn vassal_fortification(&mut self, id: EntityId) -> Vec<(BuildingKind, TileRect)> {
        self.finished_vassal_plan(id)
            .into_iter()
            .filter(|site| !matches!(site.kind, BuildingKind::Road | BuildingKind::Bridge))
            .map(|site| (site.kind, super::roads::footprint_of(&site)))
            .collect()
    }
}

fn footprint(kind: BuildingKind, t: TileCoord) -> TileRect {
    TileRect::from_xywh(t.x, t.y, kind.rules().side, kind.rules().depth)
}

fn center_of(r: TileRect) -> TileCoord {
    TileCoord::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2)
}

fn within(center: TileCoord, r: TileRect, reach: i32) -> bool {
    let c = center_of(r);
    (c.x - center.x).abs() <= reach && (c.y - center.y).abs() <= reach
}

/// First placeable tile on rings of growing radius around `at`, or `None`.
pub(super) fn spot(
    w: &GameWorld,
    player: PlayerId,
    kind: BuildingKind,
    at: TileCoord,
    reach: i32,
    refused: &BTreeMap<TileCoord, u64>,
    province: Option<u64>,
) -> Option<TileCoord> {
    (0..=reach).find_map(|r| {
        (-r..=r)
            .flat_map(|dy| (-r..=r).map(move |dx| (dx, dy)))
            .filter(|(dx, dy)| dx.abs() == r || dy.abs() == r)
            .map(|(dx, dy)| TileCoord::new(at.x + dx, at.y + dy))
            .find(|t| {
                !refused.contains_key(t)
                    && w.works_footprint(province, footprint(kind, *t))
                    && w.validate_building_placement(player, kind, *t).is_ok()
                    && w.validate_explored_footprint(player, footprint(kind, *t))
                        .is_ok()
            })
    })
}

/// Vector from the castle toward the threat: the last seen raider, else the
/// nearest enemy Town Center, else the map centre. Never zero.
pub(super) fn threat_vector(
    w: &GameWorld,
    center: TileCoord,
    player: PlayerId,
    hot: Option<TileCoord>,
) -> (i32, i32) {
    let target = hot.unwrap_or_else(|| {
        w.players()
            .filter(|p| p.player != player)
            .flat_map(|p| w.player_buildings_of(p.player, BuildingKind::TownCenter))
            .filter(|b| b.hp > 0)
            .map(|b| center_of(b.footprint))
            .min_by_key(|c| {
                (
                    super::super::placement::distance_squared(*c, center),
                    c.y,
                    c.x,
                )
            })
            .unwrap_or(TileCoord::new(
                w.config.width_tiles / 2,
                w.config.height_tiles / 2,
            ))
    });
    match (target.x - center.x, target.y - center.y) {
        (0, 0) => (0, 1),
        v => v,
    }
}

/// Find the tower already serving a work point or crossing.
pub(super) fn standing_tower(
    w: &GameWorld,
    player: PlayerId,
    at: TileCoord,
    near: i32,
    refused: &BTreeMap<TileCoord, u64>,
    province: Option<u64>,
) -> Option<(EntityId, TileCoord)> {
    (at.y - near..=at.y + near)
        .flat_map(|y| (at.x - near..=at.x + near).map(move |x| TileCoord::new(x, y)))
        .filter_map(|tile| {
            // Owner, kind and place on the stored copy; project only a tower.
            let id = w.building_at_for(player, tile)?;
            let stored = w.economy.buildings.get(&id)?;
            if stored.player != player
                || !stored.kind.is_tower()
                || center_of(stored.footprint) != tile
            {
                return None;
            }
            let b = w.building(id)?;
            (b.hp > 0
                && w.works_footprint(province, b.footprint)
                && (b.is_complete() || !refused.contains_key(&b.footprint.min)))
            .then_some((b.id, b.footprint.min))
        })
        .min()
}

pub(super) fn sites(
    w: &GameWorld,
    center: TileCoord,
    player: PlayerId,
    age: Age,
    refused: &BTreeMap<TileCoord, u64>,
    hot: Option<TileCoord>,
    settings: VassalSettings,
) -> Vec<Site> {
    let mut sites: Vec<Site> = Vec::new();
    let reach = super::ring::RING - 2;
    let province = w.economy.provinces.at(center);
    let toward = threat_vector(w, center, player, hot);
    let add = |sites: &mut Vec<Site>, kind: BuildingKind, at: TileCoord, near: i32, tier: u8| {
        let existing = if kind == BuildingKind::WatchTower {
            standing_tower(w, player, at, near, refused, province)
        } else {
            // Existing production in the inner domain serves the plan.
            w.player_buildings_of(player, kind)
                .filter(|b| {
                    b.hp > 0
                        && within(center, b.footprint, reach / 2)
                        && w.works_footprint(province, b.footprint)
                        && (b.is_complete() || !refused.contains_key(&b.footprint.min))
                })
                .map(|b| (b.id, b.footprint.min))
                .min()
        };
        if let Some((_, tile)) = existing {
            sites.push(Site::new(kind, tile, tier));
        } else if let Some(tile) = spot(w, player, kind, at, near, refused, province)
            .or_else(|| spot(w, player, kind, at, near * 3 + 3, refused, province))
        {
            sites.push(Site::new(kind, tile, tier));
        } else {
            // Nothing placeable nearby: the deficit stays (the domain is
            // blocked, not developed) until ground or a refusal clears.
            sites.push(Site::new(kind, at, tier));
        }
    };
    if age >= Age::Feudal && settings.fortification > 0 {
        // Two towers by the castle come first.
        let strength = usize::from(settings.fortification);
        let tower_start = sites.len();
        for (x, y) in [(5, -6), (-6, 5)] {
            add(
                &mut sites,
                BuildingKind::WatchTower,
                TileCoord::new(center.x + x, center.y + y),
                2,
                TIER_HOME_TOWER,
            );
        }
        // Towers guard the villagers where they work.
        let mut points: Vec<_> = [
            BuildingKind::TownCenter,
            BuildingKind::Mill,
            BuildingKind::LumberCamp,
            BuildingKind::MiningCamp,
        ]
        .into_iter()
        .flat_map(|k| w.player_buildings_of(player, k))
        .filter(|b| {
            b.hp > 0
                && within(center, b.footprint, reach)
                && w.economy
                    .provinces
                    .contains(province, center_of(b.footprint))
        })
        .map(|b| (b.id, b.footprint))
        .collect();
        points.sort_by_key(|(id, _)| *id);
        for (_, r) in points {
            let c = center_of(r);
            let at = TileCoord::new(c.x + r.width() / 2 + 2, c.y + r.height() / 2 + 2);
            add(&mut sites, BuildingKind::WatchTower, at, 3, TIER_WORK_TOWER);
        }
        let standard = sites.len() - tower_start;
        sites.truncate(tower_start + standard * strength.min(50) / 50);
        let radius = settings.ring_radius() - 3;
        let perimeter_towers = [
            (0, -1),
            (0, 1),
            (-1, 0),
            (1, 0),
            (-1, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
        ];
        for (x, y) in perimeter_towers
            .into_iter()
            .take(8 * strength.saturating_sub(50) / 50)
        {
            let at = TileCoord::new(center.x + x * radius, center.y + y * radius);
            add(&mut sites, BuildingKind::WatchTower, at, 2, TIER_WORK_TOWER);
        }
    }
    // Production behind the castle, away from the threat side.
    let (tx, ty) = (toward.0.signum(), toward.1.signum());
    let behind = TileCoord::new(center.x - tx * 10, center.y - ty * 10);
    add(
        &mut sites,
        BuildingKind::Barracks,
        behind,
        6,
        TIER_PRODUCTION,
    );
    if age >= Age::Feudal {
        for (kind, side) in [(BuildingKind::ArcheryRange, 1), (BuildingKind::Stable, -1)] {
            let at = if (tx, ty) == (0, 0) {
                TileCoord::new(behind.x + side * 6, behind.y)
            } else {
                TileCoord::new(behind.x + side * ty * 6, behind.y - side * tx * 6)
            };
            add(&mut sites, kind, at, 6, TIER_PRODUCTION);
        }
    }
    sites.extend(super::ring::sites(w, center, player, age, toward, settings));
    let mut seen = BTreeSet::new();
    sites.retain(|s| {
        w.works_footprint(province, super::roads::footprint_of(s))
            && seen.insert((s.kind as u8, s.tile))
    });
    sites
}

impl GameWorld {
    #[cfg(test)]
    fn poll_vassal_plan(&mut self, id: EntityId) {
        let pending = self
            .economy
            .vassals
            .domains
            .get_mut(&id)
            .and_then(|d| d.pending.take());
        let Some(mut pending) = pending else {
            self.economy.vassals.planning.remove(&id);
            return;
        };
        let result = pending.poll(self);
        self.finish_vassal_poll(id, pending, result);
    }
    fn finish_vassal_poll(
        &mut self,
        id: EntityId,
        pending: super::road_job::Planner,
        result: Option<Vec<Site>>,
    ) {
        if let Some(d) = self.economy.vassals.domains.get_mut(&id) {
            if let Some(roads) = result {
                self.economy.vassals.planning.remove(&id);
                d.plan
                    .retain(|s| !matches!(s.kind, BuildingKind::Road | BuildingKind::Bridge));
                d.plan.extend(roads);
                d.planned = self.tick.0;
            } else {
                d.pending = Some(pending);
            }
        }
    }
    /// Every planning domain's road search takes its step at once on workers
    /// (each reads the world, writes only its own planner); results land in
    /// domain order (#978: one after another they were 209M of R1's 1,453M
    /// main-thread instructions a tick once Vassals were uncapped).
    pub(super) fn advance_vassal_plans(&mut self) {
        let active = self
            .economy
            .vassals
            .planning
            .iter()
            .copied()
            .collect::<Vec<_>>();
        let mut polls = active
            .into_iter()
            .map(|id| {
                let pending = self
                    .economy
                    .vassals
                    .domains
                    .get_mut(&id)
                    .and_then(|d| d.pending.take());
                (id, pending, None)
            })
            .collect::<Vec<_>>();
        {
            let world = &*self;
            crate::game_world::parallel::par_each_mut(&mut polls, |(_, pending, result)| {
                if let Some(pending) = pending {
                    *result = pending.poll(world);
                }
            });
        }
        for (id, pending, result) in polls {
            let Some(pending) = pending else {
                self.economy.vassals.planning.remove(&id);
                continue;
            };
            self.finish_vassal_poll(id, pending, result);
        }
    }
    #[cfg(test)]
    pub(crate) fn vassal_planning_pending(&self, id: EntityId) -> bool {
        self.economy
            .vassals
            .domains
            .get(&id)
            .is_some_and(|d| d.pending.is_some())
    }
    #[cfg(test)]
    fn finished_vassal_plan(&mut self, id: EntityId) -> Vec<Site> {
        self.vassal_plan(id);
        while self.vassal_planning_pending(id) {
            self.poll_vassal_plan(id);
        }
        self.economy
            .vassals
            .domains
            .get(&id)
            .map(|d| d.plan.clone())
            .unwrap_or_default()
    }
}
