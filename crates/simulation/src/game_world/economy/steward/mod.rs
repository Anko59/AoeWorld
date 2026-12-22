//! A mobile Steward's current TownCenter domain and budgeted economy.
use crate::{EconomyError, GameWorld, UnitKind};
use aoe_core::{EntityId, FIXED_SUBUNITS_PER_TILE, PlayerId, WorldPosition};
use aoe_map::ResourceKind;
use std::collections::{BTreeMap, BTreeSet};
mod adopt;
mod construction;
pub(in crate::game_world) mod farming;
mod hash;
mod jobs;
mod manager;
mod navy;
mod office;
mod priority;
mod rules;
mod search;
mod snapshot;
mod status;
mod territory;
mod watchdog;
pub use rules::STEWARD_SPANS;
pub use rules::{STEWARD_RULES, StewardRules, StewardSettings, StewardWork};
pub use status::{StewardStatus, StewardWait};
pub use watchdog::STEWARD_STALL_SECONDS;

#[derive(Clone, Debug)]
pub(crate) struct Home {
    pub(crate) id: EntityId,
    pub(crate) player: PlayerId,
    /// Other active town_centers of the same player whose circles can overlap.
    pub(super) rivals: Vec<(EntityId, WorldPosition)>,
    pub(crate) town_center: Option<EntityId>,
    pub(crate) center: WorldPosition,
    pub(crate) workers: BTreeSet<EntityId>,
    /// Idle villagers no work was found for, with their next retry.
    unemployed: BTreeMap<EntityId, jobs::Unemployed>,
    pub(super) worker_after: Option<EntityId>,
    /// Villagers and boats of the player whose last stop lies in this zone,
    /// kept by events (placed on the map, stopped on a new tile, zone change).
    pub(super) members: BTreeSet<EntityId>,
    /// The one census sweep after activation or a zone change has finished.
    pub(crate) census_done: bool,
    pub(super) scan_chunk: usize,
    pub(super) scan_offset: usize,
    building_scan: snapshot::BuildingScan,
    pub(super) site_after: usize,
    pub(super) farm_after: Option<usize>,
    /// The domain offer (`steward_offer`) at which every Farm and Mill slot
    /// was tried without a site: no slot is tried again until it changes.
    pub(super) farms_full: Option<u64>,
    pub(super) repair_after: Option<EntityId>,
    /// First tick at which another shortage rebalance may be tried.
    pub(super) rebalance_after: u64,
    /// The tick by which the next full visit is due even without demand.
    pub(crate) visit_by: u64,
    /// Next broad review. A workforce change may call for hiring sooner.
    council_at: u64,
    /// Next common retry for unemployed villagers, and whether the
    /// treasury could not buy a field when they last tried.
    labour: Option<(u64, bool)>,
    pub(super) rebalance_cursor: Option<EntityId>,
    pub(super) assigned_at: BTreeMap<EntityId, u64>,
    pub(super) repair_sites: BTreeMap<EntityId, usize>,
    held_jobs: BTreeMap<EntityId, jobs::HeldJob>,
    resources: search::Search,
    regions: Option<std::sync::Arc<territory::Regions>>,
    walking: Option<std::sync::Arc<super::land::walking::Walking>>,
    /// `owns` answers from `walking`, shared with this domain's views.
    owned: std::sync::Arc<territory::Owned>,
    walk_recheck: bool,
    navy: navy::Fleet,
    pub(crate) stalls: BTreeMap<EntityId, watchdog::Stall>,
    pub(super) status: StewardStatus,
    pub(crate) settings: StewardSettings,
    /// An AI realm's office (`office/realm.rs`): no villager cap. Derived from
    /// the seat list when the Steward is registered, so not saved.
    pub(crate) realm_office: bool,
}
impl Home {
    /// The owner's villager cap for this Steward, never above the storage bound; an AI realm's
    /// office has none.
    pub(crate) fn cap(&self) -> usize {
        if self.realm_office {
            return usize::MAX;
        }
        usize::from(self.settings.cap).min(STEWARD_RULES.max_villagers)
    }
    /// The zone changed: the unit and building sweeps start again from the
    /// first chunk and the first building.
    pub(super) fn restart_sweeps(&mut self) {
        // Ownership answers are kept only while the zone stays put.
        self.owned = Default::default();
        self.council_at = 0;
        // The catchment can gain sites or lose workers on a boundary
        // change. Reopen a standing appointment at the new census.
        if let Some((deadline, _)) = &mut self.labour {
            *deadline = 0;
        }
        self.census_done = false;
        (self.scan_chunk, self.scan_offset) = (0, 0);
        self.building_scan.swept = false;
        self.building_scan.after = None;
    }
    pub(super) fn contains(&self, at: WorldPosition) -> bool {
        let dx = i64::from(at.x) - i64::from(self.center.x);
        let dy = i64::from(at.y) - i64::from(self.center.y);
        let r = i64::from(STEWARD_RULES.radius_tiles * FIXED_SUBUNITS_PER_TILE);
        dx * dx + dy * dy <= r * r
    }
}
#[derive(Debug, Default)]
pub(crate) struct Manager {
    pub(crate) active: BTreeSet<EntityId>,
    /// Active domains per player with their centres; derived from `active`.
    pub(super) by_player: BTreeMap<PlayerId, BTreeMap<EntityId, WorldPosition>>,
    pub(crate) controlled: crate::game_world::changes::Reports<(EntityId, ResourceKind)>,
    /// Reverse owner of each bounded resource-refusal context.
    pub(super) refusal_owners: BTreeMap<EntityId, EntityId>,
    /// Only accepted owner orders on an already managed worker add membership.
    /// Live units bound this set; snapshots remove idle entries, deaths remove directly.
    pub(super) manual: BTreeSet<EntityId>,
    /// Worker -> destination until an automatic arrival is adopted or cancelled.
    pub(crate) transfers: manager::Transfers,
    /// Office mode: transfers no person sees, held where the villager stands
    /// until their walk time is up (`manager/transfer.rs`). Not saved.
    pub(crate) office_transfers: BTreeMap<EntityId, (u64, aoe_core::WorldPosition)>,
    /// Villagers sent to another domain for want of work, until they work.
    pub(super) relocated: BTreeSet<EntityId>,
    /// Only set during an authoritative advance; never across an API boundary.
    pub(crate) automatic: bool,
    /// Issuing domain before a new worker has a controller. Transient within
    /// one admitted domain pass, including ordinary resource replacements.
    pub(super) ordering: Option<EntityId>,
    /// The domain this pass is visiting, already found active, and its Town
    /// Center's owner: `steward_controller` asks for every worker several
    /// times a visit and need not re-read the Town Center and its garrison.
    /// Transient within one domain's visit, like `ordering`.
    pub(super) visiting: Option<(EntityId, PlayerId)>,
    pub(super) work: StewardWork,
    /// Each tracked unit's domain (if any) and the tile it was placed from.
    pub(super) member_of: BTreeMap<EntityId, (Option<EntityId>, aoe_core::TileCoord)>,
    /// The buildings domains sweep, by player and cell; derived, not saved.
    pub(crate) sites: snapshot::sites::Sites,
}
impl GameWorld {
    pub(crate) fn register_steward(
        &mut self,
        id: EntityId,
        player: PlayerId,
        center: WorldPosition,
    ) {
        self.economy.steward_homes.insert(
            id,
            Home {
                id,
                player,
                rivals: Vec::new(),
                town_center: None,
                center,
                workers: BTreeSet::new(),
                unemployed: BTreeMap::new(),
                worker_after: None,
                members: BTreeSet::new(),
                census_done: false,
                scan_chunk: 0,
                scan_offset: 0,
                building_scan: snapshot::BuildingScan::default(),
                site_after: 0,
                farm_after: None,
                farms_full: None,
                repair_after: None,
                rebalance_after: 0,
                visit_by: 0,
                council_at: 0,
                labour: None,
                rebalance_cursor: None,
                assigned_at: BTreeMap::new(),
                repair_sites: BTreeMap::new(),
                held_jobs: BTreeMap::new(),
                resources: search::Search::default(),
                regions: None,
                walking: None,
                owned: Default::default(),
                walk_recheck: false,
                navy: navy::Fleet::default(),
                stalls: BTreeMap::new(),
                status: StewardStatus::default(),
                settings: StewardSettings::default(),
                realm_office: self.diplomacy.conquests.ai_seats.contains(&player),
            },
        );
    }
    pub fn steward_settings(&self, id: EntityId) -> Option<StewardSettings> {
        self.economy
            .steward_homes
            .get(&id)
            .map(|home| home.settings)
    }
    /// The resource this Steward's villagers would choose first right now.
    pub fn steward_favoured_resource(&self, id: EntityId) -> Option<ResourceKind> {
        let home = self.economy.steward_homes.get(&id)?;
        Some(
            self.steward_priority(home.player, home.settings.weights)?
                .kinds()[0],
        )
    }
    /// Owner command: change one of the owner's Stewards. A refused change
    /// leaves every setting untouched.
    pub fn issue_steward_settings(
        &mut self,
        player: PlayerId,
        steward: EntityId,
        settings: StewardSettings,
    ) -> Result<(), EconomyError> {
        let home = self
            .economy
            .steward_homes
            .get_mut(&steward)
            .ok_or(EconomyError::UnknownEntity)?;
        if home.player != player {
            return Err(EconomyError::NotOwner);
        }
        if !settings.is_valid() {
            return Err(EconomyError::InvalidStewardSettings);
        }
        home.settings = settings;
        home.status.settings = settings;
        let town_center = home.town_center;
        self.set_prefect_intent(steward, player, settings);
        let Some(town_center) = town_center else {
            return Ok(());
        };
        if let Some(entry) = self
            .building_mut(town_center)
            .and_then(|b| b.garrison.iter_mut().find(|g| g.unit.id == steward))
            && let Some(report) = &mut entry.steward
        {
            report.settings = settings;
        }
        Ok(())
    }
    pub fn steward_town_center(&self, id: EntityId) -> Option<EntityId> {
        self.economy
            .steward_homes
            .get(&id)
            .and_then(|home| home.town_center)
    }
    pub(crate) fn set_steward_town_center(&mut self, id: EntityId, town_center: Option<EntityId>) {
        let previous = self.steward_town_center(id);
        let footprint = town_center
            .and_then(|c| self.building(c))
            .map(|b| b.footprint);
        let center = footprint.map(|rect| {
            WorldPosition::new(
                (rect.min.x + rect.max.x) * FIXED_SUBUNITS_PER_TILE / 2,
                (rect.min.y + rect.max.y) * FIXED_SUBUNITS_PER_TILE / 2,
            )
        });
        if let Some(h) = self.economy.steward_homes.get_mut(&id) {
            if h.town_center != town_center {
                h.walking = None;
                h.regions = None;
                h.restart_sweeps();
            }
            h.town_center = town_center;
            if let Some(center) = center {
                h.center = center;
            }
        }
        let known = self
            .economy
            .steward_homes
            .get(&id)
            .map(|h| (h.player, h.center));
        let seated = known.filter(|_| town_center.is_some());
        self.set_prefect_seat(id, previous, town_center.zip(seated));
        if let Some((player, center)) = seated {
            self.economy.stewards.active.insert(id);
            self.economy
                .stewards
                .by_player
                .entry(player)
                .or_default()
                .insert(id, center);
        } else {
            self.economy.stewards.active.remove(&id);
            if let Some((player, _)) = known {
                let members = self.economy.stewards.by_player.entry(player).or_default();
                members.remove(&id);
                if members.is_empty() {
                    self.economy.stewards.by_player.remove(&player);
                }
            }
            let (workers, refused) = self
                .economy
                .steward_homes
                .get_mut(&id)
                .map(|h| {
                    h.stalls.clear();
                    h.held_jobs.clear();
                    h.repair_after = None;
                    h.rebalance_after = 0;
                    h.rebalance_cursor = None;
                    h.repair_sites.clear();
                    let refused = h.resources.clear_workers();
                    h.status = StewardStatus {
                        settings: h.settings,
                        ..StewardStatus::default()
                    };
                    h.resources = search::Search::default();
                    h.regions = None;
                    h.walking = None;
                    let ships = std::mem::take(&mut h.navy.ships);
                    h.workers.extend(ships);
                    h.navy = navy::Fleet::default();
                    h.worker_after = None;
                    h.unemployed.clear();
                    h.labour = None;
                    h.scan_chunk = 0;
                    h.scan_offset = 0;
                    h.census_done = false;
                    h.building_scan = snapshot::BuildingScan::default();
                    h.site_after = 0;
                    h.farm_after = None;
                    h.farms_full = None;
                    (std::mem::take(&mut h.workers), refused)
                })
                .unwrap_or_default();
            self.steward_release_members(id);
            for worker in workers {
                self.economy.stewards.controlled.remove(&worker);
            }
            for worker in refused {
                if self.economy.stewards.refusal_owners.get(&worker) == Some(&id) {
                    self.economy.stewards.refusal_owners.remove(&worker);
                }
            }
        }
        if let Some((player, _)) = known {
            if self.economy.walking.stewards.set(player, id, footprint) {
                // Until the player's zones are walked again (within a second),
                // the old ones would still give a neighbour's land to a domain:
                // ownership falls back to nearest-centre circles meanwhile.
                let members: Vec<_> = self
                    .economy
                    .stewards
                    .by_player
                    .get(&player)
                    .map(|m| m.keys().copied().collect())
                    .unwrap_or_default();
                for member in members {
                    if let Some(home) = self.economy.steward_homes.get_mut(&member) {
                        home.walking = None;
                        home.regions = None;
                        home.restart_sweeps();
                    }
                }
            }
            self.refresh_steward_territory(player);
        }
    }
    pub(crate) fn forget_steward(&mut self, id: EntityId) {
        self.forget_steward_worker(id);
        self.set_steward_town_center(id, None);
        self.economy.steward_homes.remove(&id);
    }
    /// Whether a Steward searched for work for this idle villager and found none.
    pub(crate) fn steward_found_no_work(&self, worker: EntityId) -> bool {
        self.steward_controller(worker)
            .and_then(|id| self.economy.steward_homes.get(&id))
            .is_some_and(|home| home.unemployed.contains_key(&worker))
    }

    pub fn steward_work(&self) -> StewardWork {
        self.economy.stewards.work
    }
    pub(crate) fn player_override(&mut self, id: EntityId) {
        if !self.economy.stewards.automatic {
            self.vassal_player_override(id);
            self.economy.stewards.transfers.remove(&id);
            if self.economy.stewards.controlled.contains_key(&id) {
                self.economy.stewards.manual.insert(id);
            }
            self.forget_steward_refusals(id);
            self.release_steward_worker(id);
        }
    }
    pub(crate) fn forget_steward_worker(&mut self, id: EntityId) {
        self.economy.stewards.transfers.remove(&id);
        self.economy.stewards.relocated.remove(&id);
        self.economy.stewards.manual.remove(&id);
        self.forget_steward_refusals(id);
        self.release_steward_worker(id);
    }
    fn release_steward_worker(&mut self, id: EntityId) {
        if let Some((steward, _)) = self.economy.stewards.controlled.remove(&id) {
            if self.economy.stewards.refusal_owners.get(&id) == Some(&steward) {
                self.forget_steward_refusals(id);
            }
            if let Some(home) = self.economy.steward_homes.get_mut(&steward) {
                home.workers.remove(&id);
                home.assigned_at.remove(&id);
                home.held_jobs.remove(&id);
                home.stalls.remove(&id);
                home.navy.ships.remove(&id);
                home.resources.forget_worker(id);
            }
        }
    }
    pub(super) fn claim_steward_worker(
        &mut self,
        steward: EntityId,
        worker: EntityId,
        kind: ResourceKind,
    ) {
        self.claim_steward(steward, worker, kind, false);
    }
    /// A transfer's arrival is claimed even above the owner's cap.
    pub(super) fn claim_steward_arrival(
        &mut self,
        steward: EntityId,
        worker: EntityId,
        kind: ResourceKind,
    ) {
        self.claim_steward(steward, worker, kind, true);
    }
    fn claim_steward(
        &mut self,
        steward: EntityId,
        worker: EntityId,
        kind: ResourceKind,
        over_cap: bool,
    ) {
        self.economy.stewards.transfers.remove(&worker);
        if self
            .economy
            .stewards
            .controlled
            .get(&worker)
            .is_some_and(|(owner, _)| *owner != steward)
        {
            self.release_steward_worker(worker);
        }
        if self
            .economy
            .stewards
            .refusal_owners
            .get(&worker)
            .is_some_and(|owner| *owner != steward)
        {
            self.forget_steward_refusals(worker);
        }
        let ship = self
            .unit(worker)
            .is_some_and(|u| u.kind == UnitKind::FishingShip);
        if let Some(home) = self.economy.steward_homes.get_mut(&steward) {
            if ship {
                home.navy.ships.insert(worker);
            } else {
                if !over_cap && !home.workers.contains(&worker) && home.workers.len() >= home.cap()
                {
                    return;
                }
                home.workers.insert(worker);
            }
            home.assigned_at.insert(worker, self.tick.0);
            self.economy
                .stewards
                .controlled
                .insert(worker, (steward, kind));
        }
    }
    /// Restrict autonomous replacement resources and drop-offs to the domain.
    pub(crate) fn managed_target_allowed(&self, worker: EntityId, at: WorldPosition) -> bool {
        self.steward_controller(worker)
            .or(self.economy.stewards.ordering)
            .and_then(|v| self.economy.steward_homes.get(&v))
            .is_none_or(|h| {
                self.unit(worker).is_some_and(|u| {
                    u.player == h.player
                        && match u.kind {
                            UnitKind::FishingShip => h.owns_water(at),
                            UnitKind::Villager => {
                                h.owns(at)
                                    && h.connects_tile(u.position.tile_floor(), at.tile_floor())
                            }
                            _ => h.owns(at),
                        }
                })
            })
    }
    /// Latest explanation of what this Steward's domain is doing.
    pub fn steward_status(&self, id: EntityId) -> Option<StewardStatus> {
        self.economy
            .steward_homes
            .get(&id)
            .filter(|_| self.economy.stewards.active.contains(&id))
            .map(|h| h.status)
    }
}
