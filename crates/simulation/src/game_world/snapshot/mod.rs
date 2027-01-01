//! Save the resumable world and restore it on a fresh copy of the map.
//!
//! A snapshot keeps the tick, economies, buildings, living units with their
//! jobs and committed routes, army groups and waypoints, queued moves, hunts,
//! animals, office settings, fog and resource changes. Restoring uses the
//! ordinary placement and order paths (derived indexes rebuilt, identities
//! kept); search frontiers restart (`RestoreReport`).
mod capture;
pub use capture::Captured;
mod captain;
mod civilisations;
pub use civilisations::CivilisationRefs;
mod cut;
mod harvest;
mod orders;
mod phase;
mod production;
mod rate;
mod records;
mod routes;
mod stage;
mod unit;
use super::{BuildingKind, ConstructionState, GameUnit, GameWorld, GameWorldError};
use aoe_core::{EntityId, REFERENCE_HZ};
pub use phase::RestorePhase;
pub use records::*;
pub(crate) use routes::{RestoringRoute, RoutePoints, SavedFormationRoute, SavedRoute};
pub use stage::{STAGE_VERSION, StageApplied, StageBuilding, StageList, StagePlayer, StageUnit};
use std::{borrow::Cow, mem::take};

impl GameWorld {
    /// Rebuilds `snapshot` into this world: freshly built from the same map,
    /// with its limits set, and holding no units or buildings yet.
    pub fn restore_snapshot(
        &mut self,
        snapshot: &WorldSnapshot,
        content_hash: [u8; 32],
        cancelled: &dyn Fn() -> bool,
    ) -> Result<RestoreReport, SnapshotError> {
        let snapshot = Cow::Borrowed(snapshot);
        self.restore_snapshot_with_probe(snapshot, content_hash, cancelled, &mut |_| {})
    }

    /// Same restore as `restore_snapshot`; `probe` is called as each phase
    /// finishes so a caller can attribute time without a clock here. A phase
    /// with several parts is reported after each, and `Rest` comes last.
    /// Give the decoder's owned snapshot to retime it in place.
    pub fn restore_snapshot_with_probe(
        &mut self,
        snapshot: Cow<'_, WorldSnapshot>,
        content_hash: [u8; 32],
        cancelled: &dyn Fn() -> bool,
        probe: &mut impl FnMut(RestorePhase),
    ) -> Result<RestoreReport, SnapshotError> {
        if snapshot.version != WORLD_SNAPSHOT_VERSION {
            return Err(SnapshotError::Version);
        }
        if !self.units.is_empty()
            || !self.economy.civilisations.is_empty()
            || !self.economy.buildings.is_empty()
            || self.animals().next().is_some()
        {
            return Err(SnapshotError::NotEmpty);
        }
        if !snapshot.entity_ids_fit() {
            return Err(SnapshotError::EntityIds);
        }
        if !self.saved_projectiles_valid(&snapshot) {
            return Err(SnapshotError::Projectiles);
        }
        if !snapshot.production_is_valid() {
            return Err(SnapshotError::Production);
        }
        if !snapshot.farm_progress_is_valid() {
            return Err(SnapshotError::FarmProgress);
        }
        let players = snapshot
            .players
            .iter()
            .map(|player| player.player)
            .collect();
        if !snapshot.diplomacy_history.valid(&players)
            || !snapshot.intelligence.valid(
                &players,
                &snapshot,
                self.config.width_tiles,
                self.config.height_tiles,
            )
            || !snapshot.chat.valid(&players)
            || !snapshot.conquests.valid(&players)
            || !snapshot.peace.valid(&players, snapshot.tick)
            || !snapshot.conquests.valid_crowns(&snapshot)
            || !snapshot.flares.valid(
                &players,
                self.config.width_tiles,
                self.config.height_tiles,
                snapshot.tick,
                REFERENCE_HZ,
            )
        {
            return Err(SnapshotError::Diplomacy);
        }
        if snapshot
            .players
            .iter()
            .any(|p| p.reserve_share().is_some_and(|s| s > 100))
            || !snapshot.civilisation_balances_are_valid(&players)
        {
            return Err(SnapshotError::Civilisation);
        }
        let mut snapshot = snapshot
            .into_owned()
            .retimed(REFERENCE_HZ, self.config.tick_hz);
        let offices = super::office::Offices::restore(take(&mut snapshot.offices))
            .ok_or(SnapshotError::Offices)?;
        for (player, rules) in take(&mut snapshot.civilisations) {
            self.set_civilisation_rules(player, rules)
                .map_err(|_| SnapshotError::Civilisation)?;
        }
        self.economy.harvest_progress = take(&mut snapshot.harvest_progress);
        self.economy.combat_reward_remainders = take(&mut snapshot.combat_reward_remainders);
        probe(RestorePhase::Rest);
        if let Some(resources) = &snapshot.resources {
            self.restore_resources_at(resources, content_hash, cancelled, snapshot.tick)
                .map_err(|error| SnapshotError::Map(error.to_string()))?;
        }
        probe(RestorePhase::Resources);
        self.register_saved_owners(&snapshot);
        // Rebuild sight after restore so temporary positions outside shelters reveal nothing.
        self.set_fog_disabled(true);
        for player in &snapshot.players {
            self.register_load_owner(player.player);
            self.economy.players.insert(player.player, *player);
            self.research_changed(player.player, None);
            self.waste.register_seat(player.player);
        }
        self.diplomacy
            .restore(&snapshot.stances, take(&mut snapshot.flares));
        for player in &snapshot.players {
            self.refresh_team_bonuses(player.player);
        }
        snapshot.assemble_campaign(self);
        for (a, b) in take(&mut snapshot.meetings) {
            if a >= b || !self.diplomacy.meetings.record(a, b) {
                return Err(SnapshotError::Diplomacy);
            }
        }
        self.diplomacy.history = take(&mut snapshot.diplomacy_history);
        self.diplomacy.chat = take(&mut snapshot.chat);
        self.diplomacy.peace = take(&mut snapshot.peace);
        self.diplomacy.rebuild_deadlines();
        // The spawn guard must see an empty throne when placing a saved
        // travelling King. Stewards already need their realm's AI flag.
        self.diplomacy
            .conquests
            .ai_seats
            .clone_from(&snapshot.conquests.ai_seats);
        if !self.restore_camps(take(&mut snapshot.camps)) {
            return Err(SnapshotError::Camps);
        }
        self.diplomacy
            .offers
            .extend(snapshot.alliance_offers.iter().copied());
        for &((a, b), tick) in &snapshot.last_hostile_ticks {
            self.diplomacy.record_hostile_damage(a, b, tick);
        }
        self.economy.spies.intel = take(&mut snapshot.intelligence);
        self.tick = aoe_core::Tick(snapshot.tick);
        self.stagger_steward_looks(snapshot.tick);
        self.economy
            .market_recovery
            .restore(snapshot.tick, &snapshot.market_recovery);
        self.economy.construction.tick = snapshot.tick;
        self.economy.queues.training.tick = snapshot.tick;
        self.economy.queues.research.tick = snapshot.tick;
        probe(RestorePhase::Rest);
        self.restore_explored(&snapshot.explored);
        probe(RestorePhase::Explored);
        let mut report = RestoreReport::default();
        // Identities are placed one at a time at their own number: buildings
        // first (a sheltered unit needs its building), then units.
        self.count_housing_once(|world| {
            for record in &snapshot.buildings {
                world.expect_id(record.id);
                world.restore_building(record, &mut report);
                if let Some(progress) = snapshot.farm_progress.get(&record.id)
                    && let Some(farm) = world.economy.farm_production.get_mut(&record.id)
                {
                    farm.progress = *progress;
                }
                world.note_works_damage(record.id);
            }
        });
        probe(RestorePhase::Buildings);
        for record in &snapshot.units {
            self.expect_id(record.unit.id);
            self.restore_unit(record, &mut report);
        }
        if !snapshot.conquests.restored_kings(self) {
            return Err(SnapshotError::Diplomacy);
        }
        self.diplomacy.conquests = take(&mut snapshot.conquests);
        self.restore_sieges();
        probe(RestorePhase::Units);
        self.restore_shelters(&snapshot.shelters);
        self.restore_idle_clocks(&snapshot.steward_idle_since);
        for &(site, vassal) in &snapshot.dispatch_sites {
            self.restore_construction_site(site, vassal);
        }
        self.economy.dispatch.cursor = snapshot.dispatch_cursor;
        self.economy.office_income = take(&mut snapshot.office_income);
        self.restore_captain_ownership(&snapshot.units);
        for record in &snapshot.units {
            if let Some(transport) = record.embarked_in {
                self.restore_embarked(record.unit.id, transport);
            }
        }
        for record in &snapshot.animals {
            if record.id.0 < super::wildlife::HERD_RECRUIT_ID_START {
                self.expect_id(record.id);
            }
            if self.restore_animal(record) {
                report.animals += 1;
            } else {
                report.animals_lost += 1;
            }
        }
        for record in &snapshot.carcasses {
            self.restore_carcass(record);
        }
        if !self.restore_herds(&snapshot.herd_recovery) {
            return Err(SnapshotError::Recovery);
        }
        self.wildlife.next_herd_recruit = snapshot.next_herd_recruit;
        self.wildlife.graze_steps = snapshot.graze_steps;
        self.next_entity_id = snapshot.next_entity_id;
        self.restore_relics(take(&mut snapshot.relics))?;
        self.restore_combatants(&mut snapshot, &mut report)?;
        for record in &snapshot.units {
            if let Some(Management::Captain { companies, .. }) = &record.management {
                self.restore_companies(record.unit.id, companies);
            }
        }
        if !self.restore_waiting_armies(take(&mut snapshot.waiting_armies), &snapshot.units) {
            return Err(SnapshotError::ArmyOrders);
        }
        self.restore_captain_recruits(&snapshot.buildings, &snapshot.units);
        self.economy.generals.reset_rosters();
        for record in &snapshot.units {
            if let Some(Management::General(c)) = &record.management
                && !self.restore_general(record.unit, c)
            {
                return Err(SnapshotError::ArmyOrders);
            }
        }
        if !self.restore_army_orders(take(&mut snapshot.army_orders)) {
            return Err(SnapshotError::ArmyOrders);
        }
        probe(RestorePhase::Rest);
        self.restore_building_memory(&snapshot.building_memory);
        self.restore_resource_memory(&snapshot.resource_memory);
        self.switch_fog(snapshot.fog_disabled, super::visibility::FOG_SLICE);
        probe(RestorePhase::FogAndVision);
        // The original job issuer is absent from the save.
        self.order_diagnostics.restored_at = Some(self.tick.0);
        self.order_diagnostics.restoring_jobs = true;
        self.resume_jobs(&snapshot, &mut report);
        self.resume_relic_orders(&mut report);
        // The checkpoint owns the offices' original parent and player intents.
        self.economy.offices = offices;
        if !self.restore_fleet(&snapshot.navy) {
            return Err(SnapshotError::Offices);
        }
        self.order_diagnostics.restoring_jobs = false;
        self.resume_engagements(&snapshot.units);
        self.stagger_restored_routes();
        self.restore_trades(&snapshot.trades);
        for &(soldier, vassal, out) in &snapshot.castle_guards {
            self.restore_castle_guard(vassal, soldier, out);
        }
        self.restore_vassal_releases(&snapshot.vassal_released);
        self.restore_labour(take(&mut snapshot.labour));
        self.restore_journeys(take(&mut snapshot.transport_trips));
        self.combat
            .records
            .restore(&snapshot.combat_records, &snapshot.projectiles);
        probe(RestorePhase::JobsAndOrders);
        for player in &snapshot.players {
            if let Some(slot) = self.economy.players.get_mut(&player.player) {
                *slot = *player;
            }
            if self.ranks.alive > 0 {
                // The number of records standing for the army cannot create housing.
                self.refresh_population_cap(player.player);
            }
        }
        self.mark_all_buildings_changed();
        self.remember_visible_buildings();
        probe(RestorePhase::FogAndVision);
        drop(snapshot);
        self.gather_units();
        self.warm_walking_ground();
        self.open_own_zones();
        probe(RestorePhase::Rest);
        self.waste.reset_observations(self.tick().0);
        Ok(self.refreshed_diffusion(report))
    }
}

#[path = "restore.rs"]
mod restore;
