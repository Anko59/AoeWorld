//! On-demand storage census for a running match. Capacities count backing
//! storage, including empty slots. For trees count live keys and values only.
//! Excludes allocator overhead, temporary work, and shared map caches the
//! host reports separately. No gameplay or publication pass calls this.
use super::{BTreeMap, GameWorld, StoredUnit};
use std::collections::{HashMap, VecDeque};

pub(crate) fn vector<T>(items: &Vec<T>) -> usize {
    items.capacity() * size_of::<T>()
}

pub(crate) fn deque<T>(items: &VecDeque<T>) -> usize {
    items.capacity() * size_of::<T>()
}

pub(crate) fn hash<K, V, S>(items: &HashMap<K, V, S>) -> usize {
    items.capacity() * size_of::<(K, V)>()
}

pub(crate) fn tree<K, V>(items: &BTreeMap<K, V>) -> usize {
    items.len() * (size_of::<K>() + size_of::<V>())
}

pub(crate) fn set<T>(values: &std::collections::BTreeSet<T>) -> usize {
    values.len() * size_of::<T>()
}

impl GameWorld {
    /// Estimated retained bytes by owner. An explicit admin sample walks
    /// the world once to count variable-length routes and building queues.
    pub fn retained_memory_bytes(&self) -> BTreeMap<&'static str, usize> {
        let mut bytes = BTreeMap::new();
        let units = &self.units;
        let dirty = &units.dirty;
        bytes.insert(
            "unit_slots",
            units.values.capacity() * size_of::<StoredUnit>(),
        );
        bytes.insert(
            "unit_owners",
            tree(&units.owned) + units.owned.values().map(tree).sum::<usize>(),
        );
        bytes.insert(
            "unit_changes",
            vector(&self.unit_changes)
                + vector(&dirty.ids)
                + vector(&dirty.words)
                + vector(&dirty.touched_words),
        );
        bytes.insert(
            "unit_index",
            self.lookup.storage_bytes() + self.chunks.storage_bytes(),
        );
        bytes.insert("wildlife", self.wildlife.storage_bytes());
        bytes.insert("formations", self.formations.storage_bytes());
        bytes.insert("ranks", self.ranks.storage_bytes());
        bytes.insert("collisions", self.collisions.storage_bytes());
        let scratch = &self.movement_scratch;
        bytes.insert(
            "movement_scratch",
            vector(&scratch.movers)
                + vector(&scratch.still_moving)
                + vector(&scratch.proposals)
                + vector(&scratch.paces),
        );
        let subscribers = &self.collision_subscribers;
        bytes.insert(
            "movement_wakes",
            self.agenda.storage_bytes()
                + self.active_movers.storage_bytes()
                + self.rides.storage_bytes()
                + scratch.changed.storage_bytes()
                + subscribers.planners.storage_bytes()
                + subscribers.errors.storage_bytes()
                + subscribers.memos.storage_bytes()
                + self.yields.storage_bytes()
                + set(&self.route_sleepers),
        );
        bytes.insert(
            "spacing",
            self.idle_spacing.storage_bytes() + self.destinations.storage_bytes(),
        );
        bytes.insert("clearance", self.clearance.storage_bytes());
        bytes.insert("land_samples", self.economy.land_samples.storage_bytes());

        let mut waypoints = 0;
        let mut planners = 0;
        for unit in units.values.iter() {
            waypoints += deque(&unit.route);
            // The boxes themselves. Search frontiers inside them vary over
            // a tick and are deliberately outside this lower bound.
            if let Some(plan) = unit.planner.as_deref() {
                planners += std::mem::size_of_val(plan);
            }
            if let Some(work) = unit.lookahead_work.as_deref() {
                planners += std::mem::size_of_val(work);
            }
        }
        bytes.insert("order_diagnostics", self.order_diagnostics.storage_bytes());
        bytes.insert("unit_waypoints", waypoints);
        bytes.insert("planner_boxes", planners);
        bytes.insert(
            "route_orders",
            self.restored_routes.storage_bytes()
                + self.move_queues.storage_bytes()
                + self
                    .move_queues
                    .values()
                    .map(|q| deque(&q.pending))
                    .sum::<usize>(),
        );

        if let crate::Terrain::Map { overlay, .. } = self.terrain() {
            bytes.insert(
                "resource_amounts",
                overlay.changed_count() * (size_of::<u64>() + size_of::<u16>()),
            );
        }

        let e = &self.economy;
        bytes.insert(
            "construction",
            e.builders.storage_bytes()
                + e.construction.storage_bytes()
                + e.dispatch.storage_bytes(),
        );
        bytes.insert(
            "training",
            e.queues.storage_bytes()
                + e.active_training.storage_bytes()
                + e.active_research.storage_bytes()
                + set(&e.queued_technologies),
        );
        bytes.insert("buildings", e.buildings.storage_bytes());
        bytes.insert(
            "building_contents",
            e.buildings
                .values()
                .map(|b| deque(&b.production_queue) + vector(&b.garrison))
                .sum(),
        );
        bytes.insert(
            "building_index",
            e.blocked_tiles.storage_bytes()
                + tree(&e.dropoffs)
                + e.dropoffs.values().map(vector).sum::<usize>()
                + tree(&e.gate_tiles)
                + e.gates.storage_bytes()
                + e.open_gates.storage_bytes(),
        );
        bytes.insert(
            "economy_orders",
            e.farm_production.storage_bytes()
                + e.garrison_orders.storage_bytes()
                + e.town_bells.storage_bytes()
                + e.occupied_garrisons.storage_bytes()
                + e.commuting.storage_bytes()
                + e.scout_searches.storage_bytes()
                + e.ejections
                    .values()
                    .map(|(_, units)| vector(units))
                    .sum::<usize>()
                + e.garrison_stewards.storage_bytes()
                + set(&e.garrison_vassals)
                + set(&e.armies_by_player)
                + e.garrison_reservations.storage_bytes()
                + e.shelter_intents.storage_bytes()
                + e.ejections.storage_bytes()
                + e.transport_journeys.storage_bytes()
                + e.embarked.storage_bytes()
                + e.scouts.storage_bytes()
                + e.trade.storage_bytes(),
        );

        let c = &self.combat;
        bytes.insert(
            "combat_orders",
            vector(&c.hp_quarters)
                + c.seekers.storage_bytes()
                + c.healers.storage_bytes()
                + c.regenerating.storage_bytes()
                + c.scalar_marches.storage_bytes()
                + c.tower_targets.storage_bytes()
                + c.target_rounds.storage_bytes()
                + c.tower_ready.storage_bytes()
                + c.trebuchets_transforming.storage_bytes()
                + c.patrols.storage_bytes()
                + c.resuming.storage_bytes()
                + c.prefetched.storage_bytes()
                + c.crowds.storage_bytes()
                + c.sealed.storage_bytes()
                + tree(&c.projectiles),
        );
        bytes.insert(
            "combat_activity",
            c.attackers.storage_bytes()
                + c.chased.storage_bytes()
                + c.held.storage_bytes()
                + set(&c.dying)
                + set(&c.impacts)
                + vector(&c.released)
                + vector(&c.reopened)
                + vector(&c.blasts)
                + hash(&c.planned_routes),
        );
        bytes.insert(
            "combat_wakes",
            c.quiet.storage_bytes() + c.healing.storage_bytes(),
        );
        bytes.insert("combat_records", c.records.storage_bytes());
        bytes.insert(
            "statistics",
            self.statistics.as_ref().map_or(0, |s| s.storage_bytes()),
        );
        bytes.insert("gatherers", e.gatherers.storage_bytes());
        bytes.insert(
            "offices",
            e.offices.storage_bytes()
                + e.office_income.storage_bytes()
                + e.provinces.storage_bytes(),
        );
        bytes.insert(
            "office_managers",
            e.stewards.storage_bytes()
                + e.vassals.storage_bytes()
                + e.captains.storage_bytes()
                + e.generals.storage_bytes(),
        );
        bytes.insert(
            "land_control",
            e.land
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .storage_bytes(),
        );
        self.vision.storage_bytes(&mut bytes, |b| {
            e.buildings
                .get(&b.id)
                .is_some_and(|current| std::ptr::eq(b, current))
        });
        e.walking.storage_bytes(&mut bytes);
        bytes.insert(
            "steward_homes",
            e.steward_homes.storage_bytes()
                + e.steward_homes
                    .values()
                    .map(|h| h.storage_bytes())
                    .sum::<usize>(),
        );
        bytes
    }
}
