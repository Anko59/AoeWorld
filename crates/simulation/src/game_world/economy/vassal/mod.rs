//! Castle-bound defensive domains. No active domains means no census or allocation.
use crate::game_world::{IdList, IdMap, IdTree};
use crate::{BuildingKind, EconomyError, GameWorld, UnitKind, UnitTask};
use aoe_core::{EntityId, PlayerId, TileCoord, TileRect, WorldPosition};
use std::collections::{BTreeMap, BTreeSet};
mod defence;
mod demo;
mod development;
mod hash;
mod office;
mod plan;
mod ring;
mod road_cache;
mod road_job;
mod road_search;
mod roads;
mod settings;
mod threat;
mod work;
use development::FoundationProgress;
pub use settings::{VassalEffects, VassalSettings};
pub use work::{VassalJob, VassalJobs};

pub const VASSAL_LIMIT: usize = 20;
/// The domain a Vassal develops, fortifies and defends: a Steward's circle.
pub const VASSAL_RADIUS: i32 = super::steward::STEWARD_RULES.radius_tiles;
/// Ticks between two visits of one domain.
const PASS_TICKS: u64 = 20;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum VassalWait {
    #[default]
    Building,
    Reserve,
    Builders,
    Blocked,
    Paused,
    Developed,
    Age,
}
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VassalSquad {
    pub holding: u8,
    pub moving: u8,
    pub attacking: u8,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct VassalStatus {
    pub military: u8,
    /// Infantry, archers, cavalry, siege and scouts, in that order.
    pub squads: [VassalSquad; 5],
    pub developed: bool,
    pub alert: bool,
    pub next: Option<BuildingKind>,
    pub wait: VassalWait,
    pub completed: u16,
    pub total: u16,
    pub responding: u16,
    pub settings: VassalSettings,
    pub effects: VassalEffects,
    pub current: VassalJobs,
    pub planned: VassalJobs,
    pub finished: VassalJobs,
}
#[derive(Debug)]
pub(crate) struct Domain {
    castle: EntityId,
    player: PlayerId,
    center: TileCoord,
    walking: Option<std::sync::Arc<super::land::walking::Walking>>,
    /// Every unit (own or foreign) on the domain's ground, kept by movement's
    /// tile changes; one box sweep after activation or a zone change.
    members: IdList,
    census: bool,
    soldiers: IdList,
    cursor: usize,
    refused: BTreeMap<TileCoord, u64>,
    /// Last foundation probed and the exclusive building-ID limit of this sweep.
    reach_scan: Option<(EntityId, u64)>,
    progress: IdMap<FoundationProgress>,
    status: VassalStatus,
    /// Cached plan (see `plan::REPLAN_TICKS`), its age and the tick it was made.
    plan: Vec<plan::Site>,
    /// Paid defensive foundations in the territory at the last survey.
    paid: Vec<EntityId>,
    plan_age: crate::Age,
    planned: u64,
    /// Earliest explicit rebuild deadline, independent of road completion.
    replan_at: Option<u64>,
    pending: Option<road_job::Planner>,
    network_dirty: bool,
    /// Next visit of the local construction and defence routine.
    next_work: u64,
    /// Full inspection of a quiet AI castle in lieu of a live movement roster.
    inspection: u64,
    border: Option<(TileCoord, TileCoord)>,
    /// Where the latest raider was seen: the threatened side is walled first.
    hot: Option<TileCoord>,
}

#[derive(Clone, Copy, Debug)]
struct Recall {
    vassal: EntityId,
    destination: Option<WorldPosition>,
    position: WorldPosition,
    movement: Option<WorldPosition>,
    solo: bool,
    called: WorldPosition,
}
/// Only used for point lookups. Cell lists index zones in domain ID order.
#[derive(Debug, Default)]
struct Cells {
    by_cell: road_cache::Lookup<(i32, i32), Vec<usize>>,
    zones: Vec<Zone>,
}

#[derive(Debug)]
struct Zone {
    id: EntityId,
    center: TileCoord,
    /// Two bits per tile, allocated only on the first walking query.
    answers: Box<[u64]>,
}

#[derive(Debug, Default)]
pub(crate) struct Manager {
    domains: IdMap<Domain>,
    controlled: IdMap<EntityId>,
    /// An owner-commanded soldier is not recruited again when its order ends.
    pub(super) manual: IdTree,
    recalls: IdMap<Recall>,
    returns: IdMap<WorldPosition>,
    planning: IdTree,
    /// The domains each tracked unit stands in.
    member_of: road_cache::Lookup<EntityId, Vec<EntityId>>,
    /// The census domains by grid cell (`office/members.rs`), rebuilt after a
    /// domain appears, goes or changes its census, not every tick.
    cells: Option<Cells>,
}
impl GameWorld {
    pub(crate) fn activate_vassal(&mut self, id: EntityId, castle: EntityId) {
        let Some(b) = self
            .building(castle)
            .filter(|b| b.kind == BuildingKind::Castle)
        else {
            return;
        };
        let center = TileCoord::new(
            (b.footprint.min.x + b.footprint.max.x) / 2,
            (b.footprint.min.y + b.footprint.max.y) / 2,
        );
        let (player, footprint) = (b.player, b.footprint);
        self.seat_castellan(castle, id, player, center);
        self.economy
            .walking
            .vassals
            .set(player, id, Some(footprint));
        self.economy.vassals.cells = None;
        self.economy.vassals.domains.insert(
            id,
            Domain {
                castle,
                player,
                center,
                walking: None,
                members: IdList::new(),
                census: false,
                soldiers: IdList::new(),
                cursor: 0,
                refused: BTreeMap::new(),
                reach_scan: None,
                progress: IdMap::new(),
                plan: Vec::new(),
                paid: Vec::new(),
                plan_age: crate::Age::Dark,
                planned: 0,
                replan_at: None,
                pending: None,
                network_dirty: false,
                next_work: self.tick.0,
                inspection: 0,
                border: None,
                hot: None,
                status: VassalStatus::default(),
            },
        );
    }
    pub fn vassal_status(&self, id: EntityId) -> Option<VassalStatus> {
        self.economy.vassals.domains.get(&id).map(|d| d.status)
    }
    pub fn vassal_controller(&self, id: EntityId) -> Option<EntityId> {
        self.economy.vassals.controlled.get(&id).copied()
    }
    fn owned_vassal(
        &mut self,
        player: PlayerId,
        id: EntityId,
    ) -> Result<&mut Domain, EconomyError> {
        let d = self
            .economy
            .vassals
            .domains
            .get_mut(&id)
            .ok_or(EconomyError::UnknownEntity)?;
        if d.player != player {
            return Err(EconomyError::NotOwner);
        }
        Ok(d)
    }

    pub(crate) fn deactivate_vassal(&mut self, id: EntityId) {
        self.economy.vassals.planning.remove(&id);
        self.economy.office_income.sites.remove(&id);
        self.economy.vassals.cells = None;
        if let Some(d) = self.economy.vassals.domains.remove(&id) {
            if let Some(seat) = self
                .economy
                .offices
                .held_by(crate::OfficeRank::Castellan, id)
            {
                self.vacate_warden(seat, id);
                self.notify_holder_lost(seat);
                self.vacate_province_steward(seat, id);
            }
            for unit in &d.members {
                if let Some(list) = self.economy.vassals.member_of.get_mut(unit) {
                    list.retain(|&domain| domain != id);
                    if list.is_empty() {
                        self.economy.vassals.member_of.remove(unit);
                    }
                }
            }
            self.economy.walking.vassals.set(d.player, id, None);
            for soldier in d.soldiers {
                self.economy.vassals.controlled.remove(&soldier);
            }
        }
        self.finish_vassal_recall(id);
    }
    pub(crate) fn release_vassal_unit(&mut self, id: EntityId) {
        if let Some(v) = self.economy.vassals.controlled.remove(&id)
            && let Some(d) = self.economy.vassals.domains.get_mut(&v)
        {
            d.soldiers.remove(&id);
        }
    }
    pub(crate) fn vassal_player_override(&mut self, id: EntityId) {
        if self.economy.stewards.automatic {
            self.recall_villager(id);
            return;
        }
        // Whoever its owner sends is no longer on loan to a Vassal's works.
        self.economy.dispatch.lent.remove(&id);
        self.economy.dispatch.hired.remove(&id);
        self.economy.dispatch.loaned.remove(&id);
        self.post_villager(id);
        if self.vassal_controller(id).is_some() {
            self.economy.vassals.manual.insert(id);
            self.release_vassal_unit(id);
        }
    }
    pub(crate) fn forget_vassal_unit(&mut self, id: EntityId) {
        self.recall_villager(id);
        self.release_vassal_unit(id);
        self.economy.vassals.manual.remove(&id);
    }
    pub(crate) fn advance_vassals(&mut self, changed: &mut Vec<EntityId>) {
        let span = self.steward_span("vassal_walk");
        self.refresh_vassal_walk();
        drop(span);
        let span = self.steward_span("vassal_members");
        self.vassal_track_members();
        drop(span);
        let span = self.steward_span("vassal_plans");
        self.advance_vassal_plans();
        drop(span);
        if self.tick.0.is_multiple_of(PASS_TICKS) && !self.economy.vassals.returns.is_empty() {
            self.finish_vassal_returns();
        }
        let span = self.steward_span("vassal_castellans");
        self.advance_castellans(changed);
        drop(span);
    }
    fn visit_vassal(
        &mut self,
        id: EntityId,
        changed: &mut Vec<EntityId>,
        march_goals: Option<&BTreeSet<TileCoord>>,
    ) {
        {
            let d = &self.economy.vassals.domains[&id];
            if !self.building(d.castle).is_some_and(|b| {
                b.hp > 0 && b.garrison.iter().any(|g| g.unit.id == id && g.unit.hp > 0)
            }) {
                self.deactivate_vassal(id);
                return;
            }
            let (center, player, census) = (d.center, d.player, d.census);
            let walking = d.walking.clone();
            let stale: Vec<_> = d
                .soldiers
                .iter()
                .copied()
                .filter(|&unit| {
                    self.unit(unit)
                        .is_none_or(|u| u.hp == 0 || self.embarked(unit))
                })
                .collect();
            for unit in stale {
                self.release_vassal_unit(unit);
            }
            let rect = TileRect::from_xywh(
                center.x - VASSAL_RADIUS,
                center.y - VASSAL_RADIUS,
                2 * VASSAL_RADIUS + 1,
                2 * VASSAL_RADIUS + 1,
            )
            .clamp(self.config.width_tiles, self.config.height_tiles);
            let mut units = Vec::new();
            if self.on_demand_garrison(id) {
                // A castle takes roll from the same spatial buckets used by
                // movement. Only a visit needs the list, sorted for recruitment.
                self.visit_units_in_rect(rect, |u| {
                    if u.hp > 0 && owns(walking.as_deref(), id, center, u.position) {
                        units.push(*u);
                    }
                });
                units.sort_unstable_by_key(|u| u.id);
                self.route_metrics.castle_rolls += 1;
                if let Some(domain) = self.economy.vassals.domains.get_mut(&id) {
                    let seconds = 6 + u64::from(id.0 % 5);
                    domain.inspection = self.tick.0 + seconds * u64::from(self.config.tick_hz);
                }
            } else {
                // The domain's own units and visitors: its member list, swept from
                // the box only after activation or a zone change.
                if !census {
                    let found = self
                        .query(rect)
                        .0
                        .into_iter()
                        .filter(|u| u.hp > 0 && owns(walking.as_deref(), id, center, u.position))
                        .map(|u| u.id)
                        .collect::<BTreeSet<_>>();
                    let old: Vec<_> = self.economy.vassals.domains[&id]
                        .members
                        .iter()
                        .copied()
                        .collect();
                    for unit in old.into_iter().filter(|u| !found.contains(u)) {
                        self.vassal_set_member(unit, id, false);
                    }
                    for unit in found {
                        self.vassal_set_member(unit, id, true);
                    }
                    if let Some(d) = self.economy.vassals.domains.get_mut(&id) {
                        d.census = true;
                        self.economy.vassals.cells = None;
                    }
                }

                let mut gone = Vec::new();
                for &unit in &self.economy.vassals.domains[&id].members {
                    match self.unit(unit) {
                        Some(u) if u.hp > 0 && !self.embarked(unit) => units.push(u),
                        _ => gone.push(unit),
                    }
                }
                for unit in gone {
                    self.vassal_set_member(unit, id, false);
                }
            }
            for u in units.iter().filter(|u| u.player == player) {
                if self.vassal_controller(u.id).is_some()
                    || self.general_controller(u.id).is_some()
                    || self.ranger_of(u.id).is_some()
                    || self.economy.vassals.manual.contains(&u.id)
                    || self.embarked(u.id)
                    || u.moving
                    || u.planning
                    || u.task != UnitTask::Idle
                    || self.economy.garrison_orders.contains_key(&u.id)
                {
                    continue;
                }
                if u.kind == UnitKind::Villager || super::general::role(u.kind).is_none() {
                    continue;
                }
                let Some(d) = self.economy.vassals.domains.get_mut(&id) else {
                    break;
                };
                if d.soldiers.len() >= VASSAL_LIMIT {
                    break;
                }
                d.soldiers.insert(u.id);
                self.economy.vassals.controlled.insert(u.id, id);
            }
            self.vassal_defend(id, &units, changed);
            self.vassal_develop(id, march_goals);
            let squads = self.vassal_squads(id);
            let Some(d) = self.economy.vassals.domains.get_mut(&id) else {
                return;
            };
            d.status.military = d.soldiers.len() as u8;
            d.status.squads = squads;
            let (castle, status) = (d.castle, d.status);
            if let Some(g) = self
                .economy
                .buildings
                .get_mut(&castle)
                .and_then(|b| b.garrison.iter_mut().find(|g| g.unit.id == id))
                && g.vassal.as_deref() != Some(&status)
            {
                g.vassal = Some(std::sync::Arc::new(status));
                self.mark_building_changed(castle);
            }
        }
    }
}
fn owns(
    walking: Option<&super::land::walking::Walking>,
    id: EntityId,
    center: TileCoord,
    at: WorldPosition,
) -> bool {
    walking.map_or_else(
        || within(center, at, VASSAL_RADIUS),
        |walking| walking.owns(id, at.tile_floor()),
    )
}
fn within(center: TileCoord, at: WorldPosition, radius: i32) -> bool {
    super::general::distance(WorldPosition::new(center.x * 1024, center.y * 1024), at)
        <= (i64::from(radius) * 1024).pow(2)
}

impl GameWorld {
    fn vassal_owns(&self, id: EntityId, at: WorldPosition) -> bool {
        self.economy
            .vassals
            .domains
            .get(&id)
            .is_some_and(|d| owns(d.walking.as_deref(), id, d.center, at))
    }

    fn refresh_vassal_walk(&mut self) {
        // Half a second away from the same player's Steward zones: one tick
        // does not carry both floods. Tick one opens every zone.
        let tick = match self.tick.0 {
            1 => 1,
            tick => tick + u64::from(self.config.tick_hz) / 2,
        };
        let due = self
            .economy
            .walking
            .vassals
            .due(tick, self.config.tick_hz, false, |player| {
                // No seats (tests, benches, all-AI hosts): everyone is watched.
                let seats = &self.vision.human_seats;
                seats.is_empty() || seats.contains(&player)
            });
        let n = due.len();
        let due = self.castle_zone_requests(due);
        self.route_metrics.deferred_castle_zones += (n - due.len()) as u64;
        self.open_vassal_zones(due);
    }

    pub(super) fn open_vassal_zones(&mut self, due: Vec<(u32, PlayerId)>) {
        // As the Steward's (`refresh_steward_walk`): floods side by side,
        // published in key order.
        let cache = &self.economy.walking;
        let built = crate::game_world::office::worker::map_due(&due, |&key| {
            cache.vassals.refresh(self, key, true)
        });
        for (key, walking) in due.into_iter().zip(built) {
            let Some(walking) = walking else {
                continue;
            };
            for id in walking.offices() {
                if let Some(domain) = self.economy.vassals.domains.get_mut(&id) {
                    if domain.walking.is_none() || walking.zone_changed(id) {
                        domain.census = false;
                        self.economy.vassals.cells = None;
                    } else if let Some(cells) = &mut self.economy.vassals.cells {
                        cells.forget(id);
                    }
                    domain.walking = Some(walking.clone());
                }
            }
            self.economy.walking.vassals.publish(key, walking, false);
        }
    }
}

impl GameWorld {
    pub(crate) fn vassal_domains_exist(&self) -> bool {
        !self.economy.vassals.domains.is_empty()
    }
}
