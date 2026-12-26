//! The domain plan, cached on the domain and rebuilt only every
//! `REPLAN_TICKS`, on an age change or when it is empty: towers by the
//! villagers' work points, production behind the castle away from the enemy,
//! the domain wall ring (see `ring`) and trunk roads serving the domain.
use super::*;
use crate::Age;
mod paused;

#[cfg(test)]
#[path = "../../tests/economy/vassal/replan.rs"]
mod replan_tests;
#[cfg(test)]
#[path = "../../tests/economy/vassal/planning/towers.rs"]
mod tower_tests;
#[cfg(test)]
#[path = "../../tests/economy/vassal/planning/towns.rs"]
mod town_tests;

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
/// often. A slower rate thinks less often.
pub(super) const REPLAN_TICKS: u64 = 1_200;
/// A refused site is re-planned around within ten seconds.
pub(super) const REFUSED_REPLAN_TICKS: u64 = 200;
/// Road-plan steps per tick of a planning domain; a due domain takes those
/// of every tick of its period at once.
pub(super) const POLL_OPERATIONS: usize = 128;

impl GameWorld {
    /// The cached plan of domain `id`, rebuilt when stale.
    pub(super) fn vassal_plan(&mut self, id: EntityId) {
        let Some(d) = self.economy.vassals.domains.get(&id) else {
            return;
        };
        if self.works_paused(d) {
            self.defer_unpaid_work(id);
            return;
        }
        let age = self.player_economy(d.player).map_or(Age::Dark, |p| p.age);
        let requested = d.replan_at.is_some_and(|at| self.tick.0 >= at);
        if !requested
            && (d.pending.is_some()
                || (!d.plan.is_empty()
                    && d.plan_age == age
                    && self.tick.0.saturating_sub(d.planned) < REPLAN_TICKS))
        {
            return;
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
            d.plan = plan;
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
    }
}

impl GameWorld {
    /// Recover paid work even outside the new plan. Read unfinished
    /// sites only, then put them in the works' kind and ID order.
    fn paid_vassal_work(
        &self,
        domain: EntityId,
        player: PlayerId,
        center: TileCoord,
    ) -> Vec<EntityId> {
        let radius_squared = u64::from(VASSAL_RADIUS.unsigned_abs()).pow(2);
        let province = self.economy.provinces.at(center);
        let kinds = [
            BuildingKind::PalisadeWall,
            BuildingKind::StoneWall,
            BuildingKind::PalisadeGate,
            BuildingKind::StoneGate,
            BuildingKind::WatchTower,
            BuildingKind::Bridge,
            BuildingKind::Road,
        ];
        let mut paid = Vec::new();
        for id in self.economy.foundations.owned(player) {
            let Some(b) = self.economy.buildings.get(&id) else {
                continue;
            };
            if let Some(rank) = kinds.iter().position(|&k| k == b.kind)
                && b.hp > 0
                && (super::super::placement::distance_squared(center, b.footprint.min)
                    <= radius_squared
                    || self.economy.dispatch.sites.get(&id) == Some(&Some(domain)))
                && self.works_building(province, b)
            {
                paid.push((rank, id));
            }
        }
        paid.sort_unstable();
        paid.into_iter().map(|(_, id)| id).collect()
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
    mut radii: std::ops::RangeInclusive<i32>,
    refused: &BTreeMap<TileCoord, u64>,
    province: Option<u64>,
) -> Option<TileCoord> {
    radii.find_map(|r| {
        let area = TileRect::from_xywh(at.x - r, at.y - r, 2 * r + 1, 2 * r + 1);
        super::super::placement::border_tiles(area).find(|t| {
            let rect = footprint(kind, *t);
            !refused.contains_key(t)
                && w.works_footprint(province, rect)
                && !w.closes_street(player, kind, rect)
                && w.validate_building_placement(player, kind, *t).is_ok()
                && w.validate_explored_footprint(player, rect).is_ok()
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
        let mut best = (u64::MAX, i32::MAX, i32::MAX);
        let mut target = TileCoord::new(w.config.width_tiles / 2, w.config.height_tiles / 2);
        for (c, owner, id) in w.economy.stewards.sites.towns_from(center.x) {
            // Equality can still win on y or x. Check current health only
            // for a candidate that can improve the answer.
            if u64::from(c.x.abs_diff(center.x)).pow(2) > best.0 {
                break;
            }
            let rank = (
                super::super::placement::distance_squared(c, center),
                c.y,
                c.x,
            );
            if owner != player
                && rank < best
                && w.economy.players.contains_key(&owner)
                && w.building(id).is_some_and(|b| b.hp > 0)
            {
                best = rank;
                target = c;
            }
        }
        target
    });
    match (target.x - center.x, target.y - center.y) {
        (0, 0) => (0, 1),
        v => v,
    }
}

/// The towers that can serve these works, including upgrades. A province
/// can have dozens of work points. Read each tower once for all of them.
pub(super) fn standing_towers(
    w: &GameWorld,
    player: PlayerId,
    refused: &BTreeMap<TileCoord, u64>,
    province: Option<u64>,
) -> impl Fn(TileCoord, i32) -> Option<(EntityId, TileCoord)> + use<> {
    let mut towers: Vec<_> = BuildingKind::ALL
        .into_iter()
        .filter(|kind| kind.is_tower())
        .flat_map(|kind| w.player_buildings_of(player, kind))
        .filter(|b| {
            b.hp > 0
                && (b.is_complete() || !refused.contains_key(&b.footprint.min))
                && w.works_footprint(province, b.footprint)
                // A public building can obscure a private foundation.
                && w.building_at_for(player, b.footprint.min) == Some(b.id)
        })
        .map(|b| (b.id, b.footprint.min))
        .collect();
    towers.sort_unstable();
    move |at, near| {
        towers
            .iter()
            .copied()
            .find(|(_, tile)| (tile.x - at.x).abs() <= near && (tile.y - at.y).abs() <= near)
    }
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
    let towers = std::cell::LazyCell::new(|| standing_towers(w, player, refused, province));
    let add = |sites: &mut Vec<Site>, kind: BuildingKind, at: TileCoord, near: i32, tier: u8| {
        let far = near * 3 + 3;
        let standing = |around: i32| {
            if kind == BuildingKind::WatchTower {
                return towers(at, around);
            }
            // Existing production in the inner domain serves the plan.
            // The kind index already visits buildings in ascending ID order.
            w.player_buildings_of(player, kind)
                .find(|b| {
                    let (x, y) = (b.footprint.min.x - at.x, b.footprint.min.y - at.y);
                    b.hp > 0
                        && (within(center, b.footprint, reach / 2)
                            || x.abs().max(y.abs()) <= around)
                        && w.works_footprint(province, b.footprint)
                        && (b.is_complete() || !refused.contains_key(&b.footprint.min))
                })
                .map(|b| (b.id, b.footprint.min))
        };
        let free = |radii| spot(w, player, kind, at, radii, refused, province);
        // A more distant building still takes precedence over a new
        // distant site. Every closer lot has already been checked.
        let tile = standing(near)
            .map(|(_, tile)| tile)
            .or_else(|| free(0..=near))
            .or_else(|| standing(far).map(|(_, tile)| tile))
            .or_else(|| free(near + 1..=far));
        // Nothing placeable nearby: the deficit stays (the domain is
        // blocked, not developed) until ground or a refusal clears.
        sites.push(Site::new(kind, tile.unwrap_or(at), tier));
    };
    if age >= Age::Feudal && settings.fortification > 0 {
        // Two towers by the castle come first.
        let strength = usize::from(settings.fortification);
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
        // The fortification setting keeps a prefix of the home and
        // work-point towers. Choose that prefix before scouting for land.
        let home = [(5, -6), (-6, 5)].map(|(x, y)| {
            (
                TileCoord::new(center.x + x, center.y + y),
                2,
                TIER_HOME_TOWER,
            )
        });
        let standard = home.len() + points.len();
        let work = points.into_iter().map(|(_, r)| {
            let c = center_of(r);
            let at = TileCoord::new(c.x + r.width() / 2 + 2, c.y + r.height() / 2 + 2);
            (at, 3, TIER_WORK_TOWER)
        });
        let count = standard * strength.min(50) / 50;
        for (at, near, tier) in home.into_iter().chain(work).take(count) {
            add(&mut sites, BuildingKind::WatchTower, at, near, tier);
        }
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
        let result = pending.poll(self, POLL_OPERATIONS);
        self.finish_vassal_poll(id, pending, result);
    }
    pub(super) fn finish_vassal_poll(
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
