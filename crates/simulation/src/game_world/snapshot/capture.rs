//! What a save reads of the world, on every core.
//!
//! The match stands still while its world is read, so only what needs the
//! world happens here; `Captured::finish` does the rest while the game goes on.
use super::{SavedRoute, SavedWork, UnitRecord, WORLD_SNAPSHOT_VERSION, WorldSnapshot};
use crate::game_world::{
    GameUnit, GameWorld, GarrisonedUnit, IdMap, StoredUnit, parallel::par_map_each,
};
use aoe_core::{EntityId, REFERENCE_HZ, TileCoord, TileRect, WorldPosition};

/// A world as it stood between two ticks, not yet in the form of a save.
pub struct Captured {
    /// Everything but the units, in the world's own ticks.
    rest: WorldSnapshot,
    /// In the world's order, with `None` for the dead.
    units: Vec<Option<UnitRecord>>,
    tick_hz: u32,
}

impl Captured {
    /// The save: units by their number, and every time in reference ticks, so
    /// it resumes at any rate.
    pub fn finish(self) -> WorldSnapshot {
        let mut snapshot = self.rest;
        snapshot.units = self.units.into_iter().flatten().collect();
        snapshot.units.sort_by_key(|record| record.unit.id);
        snapshot.retimed(self.tick_hz, REFERENCE_HZ)
    }
}

impl GameWorld {
    /// The resumable state of this game; `content_hash` binds the resource
    /// changes to the map package.
    pub fn snapshot(&self, content_hash: [u8; 32]) -> Option<WorldSnapshot> {
        self.capture(content_hash).map(Captured::finish)
    }

    /// The part of [`GameWorld::snapshot`] that needs the world.
    pub fn capture(&self, content_hash: [u8; 32]) -> Option<Captured> {
        let resources = self.resource_snapshot(content_hash);
        let assignments: IdMap<(u64, Option<EntityId>)> = self
            .economy
            .gatherers
            .assignments()
            .into_iter()
            .map(|(id, node, farm)| (id, (node, farm)))
            .collect();
        let mut units = par_map_each(&self.units, |stored| {
            (stored.state.hp > 0 && stored.state.death_tick.is_none())
                .then(|| self.unit_record(stored, &assignments))
        });
        for building in self.economy.buildings.values() {
            for held in &building.garrison {
                units.push(Some(self.held_record(held, building.id)));
            }
        }
        for (footprint, waiting) in self.economy.ejections.values() {
            // A councillor would die on the way out.
            for held in waiting.iter().filter(|g| !g.unit.kind.is_councillor()) {
                units.extend(self.leaving_record(held, *footprint).map(Some));
            }
        }
        let rest = WorldSnapshot {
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
            peace: self.diplomacy.peace.clone(),
            camps: self.economy.camps.clone(),
            waiting_armies: self.economy.captains.vacancies.clone(),
            army_orders: self.economy.army_orders.clone(),
            alliance_offers: self.diplomacy.offers.iter().copied().collect(),
            meetings: self.diplomacy.meetings.order.clone(),
            intelligence: self.economy.spies.intel.clone(),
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
            units: Vec::new(),
            formations: self.formation_records(),
            animals: self.animal_records(),
            carcasses: self.carcass_records(),
            trades: self.trade_records(),
            castle_guards: self.castle_guards(),
            vassal_released: self.vassal_releases(),
            labour: self.saved_labour(),
            transport_trips: self.saved_journeys(),
            graze_steps: self.wildlife_graze_steps(),
            relics: self.relics.clone(),
            wildlife_ranges: self.range_records(),
            next_herd_recruit: self.wildlife.next_herd_recruit,
            explored: self.explored_records(),
            building_memory: self.building_memory_records(),
            resource_memory: self.resource_memory_records(),
            next_projectile: self.combat.next_projectile,
            projectiles: self.projectiles().copied().collect(),
            shelters: self.shelter_records(),
            steward_idle_since: self.idle_clock_records(),
            combat_records: self.combat.records.checkpoint(self.projectiles()),
            offices: self.economy.offices.snapshot(),
            navy: self.fleet_checkpoint(),
        };
        Some(Captured {
            rest,
            units,
            tick_hz: self.config.tick_hz,
        })
    }

    /// Somebody inside `building`.
    fn held_record(&self, held: &GarrisonedUnit, building: EntityId) -> UnitRecord {
        UnitRecord {
            unit: held.unit,
            next_hit_tick: held.next_hit_tick,
            transform_until: None,
            swing_started: None,
            scalar_attack_move: None,
            patrol: None,
            gather: SavedWork::Idle,
            build: None,
            build_queue: Vec::new(),
            garrison_in: Some(building),
            move_to: None,
            trip: None,
            route: None,
            queue: Vec::new(),
            hunt: None,
            garrison_order: None,
            shelter_intent: held.intent,
            embarked_in: None,
            captain_controller: self.captain_of(held.unit.id),
            captain_order_tick: self.saved_order_tick(held.unit.id),
            management: self.management_of(held.unit.id, held.unit.kind),
        }
    }

    /// Somebody still waiting for room to leave a building that is gone: a load
    /// puts it on the free ground nearest to the middle of where that stood.
    fn leaving_record(&self, held: &GarrisonedUnit, stood: TileRect) -> Option<UnitRecord> {
        let middle = TileCoord::new(
            (stood.min.x + stood.max.x) / 2,
            (stood.min.y + stood.max.y) / 2,
        );
        let mut record = self.held_record(held, held.unit.id);
        record.unit.position = WorldPosition::from_tile_center(middle).ok()?;
        record.unit.previous_position = record.unit.position;
        record.garrison_in = None;
        record.shelter_intent = Default::default();
        Some(record)
    }

    fn unit_record(
        &self,
        stored: &StoredUnit,
        assignments: &IdMap<(u64, Option<EntityId>)>,
    ) -> UnitRecord {
        UnitRecord {
            unit: GameUnit {
                holds_relic: false,
                // An order given since its last step must not save it as a soldier.
                task: if stored.deserting {
                    crate::UnitTask::Deserting
                } else {
                    stored.state.task
                },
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
                || self.hunting_swing(stored.state.id).is_some()
            {
                self.native_attack_started(stored.state.id).map(|t| t.0)
            } else {
                None
            },
            // A soldier detached from a march to fight has no formation
            // record. Preserve its own slot even if the target has died.
            scalar_attack_move: self
                .offensive_resume(stored.state.id)
                .map(|resume| resume.slot)
                .or_else(|| self.scalar_march_destination(stored.state.id)),
            patrol: self.combat.patrols.get(&stored.state.id).copied(),
            gather: assignments.get(&stored.state.id).map_or_else(
                || self.saved_engagement(stored.state.id),
                |&site| self.snapshot_work(stored.state.id, site),
            ),
            build: self
                .economy
                .builders
                .get(&stored.state.id)
                .map(|task| (task.building, task.works_repair)),
            build_queue: self
                .economy
                .builders
                .get(&stored.state.id)
                .map_or_else(Vec::new, |task| task.queue.clone()),
            garrison_in: None,
            move_to: stored
                .formation
                .is_none()
                .then_some(stored.order)
                .filter(|_| !self.relics.orders.contains_key(&stored.state.id))
                .flatten()
                .map(|o| o.destination),
            trip: self
                .economy
                .commuting
                .get(&stored.state.id)
                .map(|&(due, _)| (stored.planning_since, due)),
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
                .or_else(|| self.economy.safety.sorties.get(&stored.state.id))
                .copied()
                .unwrap_or_default(),
            embarked_in: self.economy.embarked.get(&stored.state.id).copied(),
            captain_controller: self.captain_of(stored.state.id),
            captain_order_tick: self.saved_order_tick(stored.state.id),
            management: self.management_of(stored.state.id, stored.state.kind),
        }
    }

    fn saved_order_tick(&self, id: EntityId) -> Option<u64> {
        let soldier = self.economy.captains.manual.get(&id).copied();
        soldier.or_else(|| self.villager_post_tick(id))
    }
}
