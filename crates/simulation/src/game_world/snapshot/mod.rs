//! Save and resume: the part of a running game that people care about, as a
//! plain value, and the way back into a freshly built world of the same map.
//!
//! A snapshot keeps the tick, economies, buildings, living units with their
//! jobs and committed routes, army groups and waypoints, queued moves, hunts,
//! animals, office settings, fog and resource changes. Restoring uses the
//! ordinary placement and order paths (derived indexes rebuilt, identities
//! kept); search frontiers, trade runs and carcasses restart (`RestoreReport`).
mod civilisation_balances;
mod general;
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
use std::{borrow::Cow, collections::BTreeMap, mem::take};

impl GameWorld {
    /// The resumable state of this game; `content_hash` binds the resource
    /// changes to the map package.
    pub fn snapshot(&self, content_hash: [u8; 32]) -> Option<WorldSnapshot> {
        let resources = self.resource_snapshot(content_hash);
        let assignments: BTreeMap<EntityId, (u64, Option<EntityId>)> = self
            .economy
            .gatherers
            .assignments()
            .into_iter()
            .map(|(id, node, farm)| (id, (node, farm)))
            .collect();
        let mut units: Vec<UnitRecord> = self
            .units
            .iter()
            .filter(|stored| stored.state.hp > 0 && stored.state.death_tick.is_none())
            .map(|stored| UnitRecord {
                unit: GameUnit {
                    holds_relic: false,
                    ..stored.state
                },
                next_hit_tick: stored.next_hit_tick,
                transform_until: self
                    .combat
                    .trebuchets_transforming
                    .get(&stored.state.id)
                    .copied(),
                swing_started: if self
                    .attack_windup(stored.state.player, stored.state.kind)
                    .is_some()
                {
                    self.native_attack_started(stored.state.id).map(|t| t.0)
                } else {
                    None
                },
                scalar_attack_move: self.scalar_march_destination(stored.state.id),
                patrol: self.combat.patrols.get(&stored.state.id).copied(),
                gather: assignments.get(&stored.state.id).copied(),
                build: self
                    .economy
                    .builders
                    .get(&stored.state.id)
                    .map(|task| (task.building, task.works_repair)),
                garrison_in: None,
                move_to: stored
                    .formation
                    .is_none()
                    .then_some(stored.order)
                    .filter(|_| !self.relics.orders.contains_key(&stored.state.id))
                    .flatten()
                    .map(|o| o.destination),
                queue: self.snapshot_pending_moves(stored.state.id),
                route: stored
                    .formation
                    .is_none()
                    .then(|| SavedRoute::new(stored, stored.state.position))
                    .flatten(),
                hunt: self.hunting_target(stored.state.id),
                garrison_order: self.economy.garrison_orders.get(&stored.state.id).copied(),
                shelter_intent: self
                    .economy
                    .shelter_intents
                    .get(&stored.state.id)
                    .copied()
                    .unwrap_or_default(),
                embarked_in: self.economy.embarked.get(&stored.state.id).copied(),
                general_controller: self.general_controller(stored.state.id),
                general_order_tick: self.economy.generals.manual.get(&stored.state.id).copied(),
                management: self.management_of(stored.state.id, stored.state.kind),
            })
            .collect();
        for building in self.economy.buildings.values() {
            for held in &building.garrison {
                units.push(UnitRecord {
                    unit: held.unit,
                    next_hit_tick: held.next_hit_tick,
                    transform_until: None,
                    swing_started: None,
                    scalar_attack_move: None,
                    patrol: None,
                    gather: None,
                    build: None,
                    garrison_in: Some(building.id),
                    move_to: None,
                    route: None,
                    queue: Vec::new(),
                    hunt: None,
                    garrison_order: None,
                    shelter_intent: held.intent,
                    embarked_in: None,
                    general_controller: self.general_controller(held.unit.id),
                    general_order_tick: self.economy.generals.manual.get(&held.unit.id).copied(),
                    management: self.management_of(held.unit.id, held.unit.kind),
                });
            }
        }
        units.sort_by_key(|record| record.unit.id);
        // A save holds reference ticks, so it resumes at any rate.
        let snapshot = WorldSnapshot {
            version: WORLD_SNAPSHOT_VERSION,
            tick: self.tick.0,
            next_entity_id: self.next_entity_id,
            fog_disabled: self.fog_disabled(),
            hp_quarters: self.combat.hp_quarters.clone(),
            players: self.economy.players.values().copied().collect(),
            combat_reward_remainders: self.economy.combat_reward_remainders.clone(),
            civilisations: self
                .economy
                .civilisations
                .iter()
                .enumerate()
                .filter_map(|(index, seat)| {
                    Some((
                        aoe_core::PlayerId(index as u16),
                        seat.as_ref()?.rules.clone(),
                    ))
                })
                .collect(),
            harvest_progress: self.economy.harvest_progress.clone(),
            farm_progress: self
                .economy
                .farm_production
                .iter()
                .map(|(&id, production)| (id, production.progress))
                .collect(),
            stances: self.diplomacy.records().collect(),
            diplomacy_history: self.diplomacy.history.clone(),
            flares: self.diplomacy.saved_flares(self.tick.0),
            chat: self.diplomacy.chat.clone(),
            conquests: self.diplomacy.conquests.clone(),
            alliance_offers: self.diplomacy.offers.iter().copied().collect(),
            last_hostile_ticks: self
                .diplomacy
                .last_hostile_ticks
                .iter()
                .map(|(&pair, &tick)| (pair, tick))
                .collect(),
            market_recovery: self.economy.market_recovery.snapshot(self.tick.0),
            resources,
            buildings: self.snapshot_buildings(),
            dispatch_sites: self
                .economy
                .dispatch
                .sites
                .iter()
                .map(|(&site, &v)| (site, v))
                .collect(),
            dispatch_cursor: self.economy.dispatch.cursor,
            office_income: self.economy.office_income.clone(),
            units,
            formations: self.formation_records(),
            animals: self.animal_records(),
            graze_steps: self.wildlife_graze_steps(),
            relics: self.relics.clone(),
            herd_recovery: self.herd_records(),
            next_herd_recruit: self.wildlife.next_herd_recruit,
            explored: self.explored_records(),
            building_memory: self.building_memory_records(),
            resource_memory: self.resource_memory_records(),
            next_projectile: self.combat.next_projectile,
            projectiles: self.projectiles().copied().collect(),
            town_bells: self.economy.town_bells.iter().copied().collect(),
            steward_idle_since: self.idle_clock_records(),
            combat_records: self.combat.records.checkpoint(self.projectiles()),
            offices: self.economy.offices.snapshot(),
            navy: self.fleet_checkpoint(),
        };
        Some(snapshot.retimed(self.config.tick_hz, REFERENCE_HZ))
    }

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
            || !snapshot.chat.valid(&players)
            || !snapshot.conquests.valid(&players)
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
        if !snapshot.civilisation_balances_are_valid(&players) {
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
        // Sheltered units are briefly placed outside before re-entering their
        // building. Those temporary positions must not explore the new layout.
        // Rebuild sight once every entity has its final restored position.
        self.set_fog_disabled(true);
        for player in &snapshot.players {
            self.economy.players.insert(player.player, *player);
        }
        self.diplomacy
            .restore(&snapshot.stances, take(&mut snapshot.flares));
        for player in &snapshot.players {
            self.refresh_team_bonuses(player.player);
        }
        self.diplomacy.history = take(&mut snapshot.diplomacy_history);
        self.diplomacy.chat = take(&mut snapshot.chat);
        self.diplomacy.conquests = take(&mut snapshot.conquests);
        self.diplomacy
            .offers
            .extend(snapshot.alliance_offers.iter().copied());
        self.diplomacy.last_hostile_ticks = snapshot.last_hostile_ticks.iter().copied().collect();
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
        probe(RestorePhase::Units);
        self.restore_town_bells(&snapshot.town_bells);
        self.restore_idle_clocks(&snapshot.steward_idle_since);
        for &(site, vassal) in &snapshot.dispatch_sites {
            self.restore_construction_site(site, vassal);
        }
        self.economy.dispatch.cursor = snapshot.dispatch_cursor;
        self.economy.office_income = take(&mut snapshot.office_income);
        self.restore_general_ownership(&snapshot.units);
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
        if !self.restore_herds(&snapshot.herd_recovery) {
            return Err(SnapshotError::Recovery);
        }
        self.wildlife.next_herd_recruit = snapshot.next_herd_recruit;
        self.wildlife.graze_steps = snapshot.graze_steps;
        self.next_entity_id = snapshot.next_entity_id;
        self.restore_relics(take(&mut snapshot.relics))?;
        self.combat.hp_quarters = take(&mut snapshot.hp_quarters);
        self.combat.next_projectile = snapshot.next_projectile;
        for &p in &snapshot.projectiles {
            self.combat.impacts.insert((p.impact, p.id));
            self.combat.projectiles.insert(p.id, p);
        }
        if report.units_lost + report.buildings_lost > 0 {
            return Err(SnapshotError::Unplaced {
                units: report.units_lost,
                buildings: report.buildings_lost,
            });
        }
        self.restore_general_recruits(&snapshot.buildings, &snapshot.units);
        probe(RestorePhase::Rest);
        self.restore_building_memory(&snapshot.building_memory);
        self.restore_resource_memory(&snapshot.resource_memory);
        self.set_fog_disabled(snapshot.fog_disabled);
        probe(RestorePhase::FogAndVision);
        // The original job issuer is absent from the save.
        self.order_diagnostics.restoring_jobs = true;
        self.resume_jobs(&snapshot, &mut report);
        self.resume_relic_orders(&mut report);
        // The checkpoint owns the offices' original parent and player intents.
        self.economy.offices = offices;
        if !self.restore_fleet(&snapshot.navy) {
            return Err(SnapshotError::Offices);
        }
        self.order_diagnostics.restoring_jobs = false;
        self.stagger_restored_routes();
        self.rebind_trade_units();
        self.combat
            .records
            .restore(&snapshot.combat_records, &snapshot.projectiles);
        probe(RestorePhase::JobsAndOrders);
        for player in &snapshot.players {
            if let Some(slot) = self.economy.players.get_mut(&player.player) {
                *slot = *player;
            }
        }
        self.mark_all_buildings_changed();
        self.remember_visible_buildings();
        probe(RestorePhase::FogAndVision);
        // Releasing the rest of a large save takes time too.
        drop(snapshot);
        probe(RestorePhase::Rest);
        Ok(self.refreshed_diffusion(report))
    }

    fn saved_projectiles_valid(&self, snapshot: &WorldSnapshot) -> bool {
        snapshot.projectiles.len() <= self.economy.limits.projectiles
            && snapshot
                .projectiles
                .windows(2)
                .all(|pair| pair[0].id < pair[1].id)
            && snapshot.projectiles.iter().all(|p| {
                p.id < snapshot.next_projectile
                    && p.launched.0 <= snapshot.tick
                    && snapshot.tick < p.impact.0
                    && self.config.valid_ground_position(p.from)
                    && self.config.valid_ground_position(p.to)
            })
    }

    /// The next allocation hands out `id`.
    fn expect_id(&mut self, id: EntityId) {
        self.next_entity_id = u64::from(id.0);
        self.combat.hp_quarters.resize(id.0 as usize, 0);
    }

    fn restore_building(&mut self, record: &BuildingRecord, report: &mut RestoreReport) {
        let complete = record.state == ConstructionState::Complete;
        let placed = self.insert_building_shape(
            record.player,
            record.kind,
            record.footprint,
            complete && record.kind != BuildingKind::Bridge,
            record.bridge_span,
        );
        let Ok(id) = placed else {
            report.buildings_lost += 1;
            return;
        };
        if id != record.id {
            report.buildings_lost += 1;
            return;
        }
        if record.state != ConstructionState::Planned && self.start_foundation(id).is_err() {
            self.remove_building(id);
            if record.kind == BuildingKind::Bridge && complete {
                report.bridges_dropped += 1;
                return;
            }
            report.buildings_lost += 1;
            return;
        }
        let Some(building) = self.building_mut(id) else {
            return;
        };
        building.age = record.age;
        building.production_queue = record.production_queue.iter().copied().collect();
        building.last_production_id = record.last_production_id;
        building.last_hit = record.last_hit;
        building.work_done = record.work_done;
        building.work_total = record.work_total;
        building.construction_paid = record.construction_paid;
        building.hp = record.hp;
        building.max_hp = record.max_hp;
        // Outpost sight comes from the shared rule and the restored owner's research
        // applied by insert_building_shape.
        if record.kind != BuildingKind::Outpost {
            building.los = record.los;
        }
        building.food_remaining = record.food_remaining;
        building.gate_open = record.gate_open;
        building.gate_locked = record.gate_locked;
        building.rally_point = record.rally_point;
        building.farm_reseeds = record.farm_reseeds;
        for entry in &record.production_queue {
            if let Some(tech) = entry.kind.technology() {
                self.economy
                    .queued_technologies
                    .insert((record.player, tech as u8));
            }
        }
        self.start_production_head(id);
        if complete && record.kind.is_gate() {
            self.restore_gate(id, record.gate_open);
        }
        if complete && let Some(span) = record.bridge_span {
            if let Some(bridge) = self.building_mut(id) {
                bridge.state = ConstructionState::Complete;
            }
            self.unindex_foundation(id, record.player, record.footprint);
            self.restore_bridge_deck(span);
        }
        report.buildings += 1;
    }
}
