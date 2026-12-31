use super::Economy;

impl Economy {
    pub(crate) fn update_hash(&self, hash: &mut blake3::Hasher, tick: u64) {
        self.hash_garrisons(hash);
        // Pending rendezvous affect future movement and must participate in replay.
        if !self.transport_journeys.is_empty() {
            hash.update(b"shore-rendezvous");
            hash.update(&(self.transport_journeys.len() as u64).to_le_bytes());
        }
        for (ship, job) in &self.transport_journeys {
            hash.update(&ship.0.to_le_bytes());
            hash.update(&job.player.0.to_le_bytes());
            hash.update(&[u8::from(job.unloading), job.passengers.len() as u8]);
            for id in &job.passengers {
                hash.update(&id.0.to_le_bytes());
            }
            for coord in [job.land.x, job.land.y, job.water.x, job.water.y] {
                hash.update(&coord.to_le_bytes());
            }
        }
        self.hash_steward_manager(hash);
        self.hash_captains(hash);
        self.hash_generals(hash);
        self.army_orders.hash(hash);
        self.hash_abbots(hash);
        self.hash_rangers(hash);
        self.hash_spies(hash);
        self.hash_vassals(hash);
        self.hash_main_roads(hash);
        if !self.dispatch.sites.is_empty() {
            hash.update(b"construction-dispatch");
            hash.update(
                &self
                    .dispatch
                    .cursor
                    .map_or(u32::MAX, |id| id.0)
                    .to_le_bytes(),
            );
            hash.update(&(self.dispatch.sites.len() as u64).to_le_bytes());
            for (site, vassal) in &self.dispatch.sites {
                hash.update(&site.0.to_le_bytes());
                hash.update(&vassal.map_or(u32::MAX, |id| id.0).to_le_bytes());
            }
        }
        if !self.dispatch.hired.is_empty() {
            hash.update(b"construction-hired");
            for worker in &self.dispatch.hired {
                hash.update(&worker.0.to_le_bytes());
            }
        }
        if !self.dispatch.loaned.is_empty() {
            hash.update(b"construction-loaned");
            for (worker, steward) in &self.dispatch.loaned {
                hash.update(&worker.0.to_le_bytes());
                hash.update(&steward.0.to_le_bytes());
            }
        }
        if !self.dispatch.lent.is_empty() {
            use super::gathering::WorkTarget;
            hash.update(b"construction-lent");
            for (worker, (kind, target)) in &self.dispatch.lent {
                let (tag, id) = match *target {
                    WorkTarget::Node(id) => (0, id),
                    WorkTarget::Farm(id) => (1, u64::from(id.0)),
                    WorkTarget::Animal(id) => (2, u64::from(id.0)),
                };
                hash.update(&worker.0.to_le_bytes());
                hash.update(&[*kind as u8, tag]);
                hash.update(&id.to_le_bytes());
            }
        }
        hash.update(&(self.income.len() as u64).to_le_bytes());
        for (player, income) in &self.income {
            hash.update(&player.0.to_le_bytes());
            income.update_hash(hash);
        }
        hash.update(&(self.steward_homes.len() as u64).to_le_bytes());
        for (id, home) in &self.steward_homes {
            hash.update(&id.0.to_le_bytes());
            hash.update(&[u8::from(home.town_center.is_some())]);
            if let Some(castle) = home.town_center {
                hash.update(&castle.0.to_le_bytes());
            }
            hash.update(&home.center.x.to_le_bytes());
            hash.update(&home.center.y.to_le_bytes());
        }
        if !self.steward_idle_since.is_empty() {
            hash.update(b"steward idle since");
            hash.update(&(self.steward_idle_since.len() as u64).to_le_bytes());
            for ((player, id), clock) in &self.steward_idle_since {
                hash.update(&player.0.to_le_bytes());
                hash.update(&id.0.to_le_bytes());
                hash.update(&clock.since.to_le_bytes());
                hash.update(&clock.at.x.to_le_bytes());
                hash.update(&clock.at.y.to_le_bytes());
            }
        }
        hash.update(&(self.cargo.len() as u64).to_le_bytes());
        for (ship, ids) in &self.cargo {
            hash.update(&ship.0.to_le_bytes());
            hash.update(&(ids.len() as u64).to_le_bytes());
            for id in ids {
                hash.update(&id.0.to_le_bytes());
            }
        }
        hash.update(&(self.embarked.len() as u64).to_le_bytes());
        for (id, ship) in &self.embarked {
            hash.update(&id.0.to_le_bytes());
            hash.update(&ship.0.to_le_bytes());
        }
        self.hash_trade(hash);
        hash.update(&(self.scout_searches.len() as u64).to_le_bytes());
        for id in &self.scout_searches {
            hash.update(&id.0.to_le_bytes());
        }
        hash.update(&(self.scouts.len() as u64).to_le_bytes());
        for (id, job) in &self.scouts {
            hash.update(&id.0.to_le_bytes());
            job.update_hash(hash);
        }
        hash.update(&(self.scouted_out.len() as u64).to_le_bytes());
        for (ground, land) in &self.scouted_out {
            land.update_hash(ground, hash);
        }
        hash.update(&(self.players.len() as u64).to_le_bytes());
        for player in self.players.values() {
            hash.update(&player.player.0.to_le_bytes());
            player.hash_reserve(hash);
            for amount in [
                player.stockpile.food,
                player.stockpile.wood,
                player.stockpile.gold,
                player.stockpile.stone,
            ] {
                hash.update(&amount.to_le_bytes());
            }
            hash.update(&player.population_used.to_le_bytes());
            hash.update(&player.upkeep_remainder.to_le_bytes());
            hash.update(&[u8::from(player.upkeep_shortage)]);
            hash.update(&player.upkeep_slow_ticks.to_le_bytes());
            hash.update(&player.wood_remainder.to_le_bytes());
            hash.update(&[player.wood_short_seconds]);
            hash.update(&player.population_cap.to_le_bytes());
            hash.update(&[player.age as u8]);
            hash.update(&player.researched.to_le_bytes());
            for price in [
                player.market_prices.wood,
                player.market_prices.food,
                player.market_prices.stone,
            ] {
                hash.update(&price.to_le_bytes());
            }
        }
        self.market_recovery.update_hash(hash);
        hash.update(&(self.open_gates.len() as u64).to_le_bytes());
        for id in &self.open_gates {
            hash.update(&id.0.to_le_bytes());
        }
        let hash = &mut crate::game_world::hash::Stream::new(hash);
        hash.update(&(self.buildings.len() as u64).to_le_bytes());
        for stored in self.buildings.values() {
            let building = self.queues.project(self.construction.project(stored));
            if building.gate_locked {
                hash.update(b"locked-gate");
                hash.update(&building.id.0.to_le_bytes());
            }
            hash.update(&[building.farm_reseeds]);
            hash.update(&building.upkeep_from.unwrap_or(u64::MAX).to_le_bytes());
            if let Some(span) = building.bridge_span {
                hash.update(&[u8::from(span.wooden)]);
                for c in [span.from.x, span.from.y, span.to.x, span.to.y] {
                    hash.update(&c.to_le_bytes());
                }
            }
            super::training::rally::hash_rally(hash, building.rally_point);
            hash.update(&building.id.0.to_le_bytes());
            hash.update(&building.player.0.to_le_bytes());
            hash.update(&[building.kind as u8, building.age as u8]);
            if building.kind == super::BuildingKind::Farm {
                hash.update(&[u8::from(self.farm_production.contains_key(&building.id))]);
                if let Some(production) = self.farm_production.get(&building.id) {
                    production.update_hash(hash);
                }
            }
            for coord in [
                building.footprint.min.x,
                building.footprint.min.y,
                building.footprint.max.x,
                building.footprint.max.y,
            ] {
                hash.update(&coord.to_le_bytes());
            }
            hash.hit(building.last_hit);
            hash.update(&[building.state as u8, building.los]);
            for value in [building.work_done, building.work_total] {
                hash.update(&value.to_le_bytes());
            }
            if !building.is_complete() {
                let paid = building.construction_paid;
                for value in [paid.food, paid.wood, paid.gold, paid.stone] {
                    hash.update(&value.to_le_bytes());
                }
            }
            for value in [building.hp, building.max_hp] {
                hash.update(&value.to_le_bytes());
            }
            hash.update(
                &building
                    .food_remaining
                    .map_or(u32::MAX, u32::from)
                    .to_le_bytes(),
            );
            super::training::production::hash_production(hash, &building);
        }
        hash.update(&(self.gatherers.len() as u64).to_le_bytes());
        for (id, task) in &self.gatherers {
            hash.update(&id.0.to_le_bytes());
            hash.update(&task.node.to_le_bytes());
            hash.update(&[task.fish.map_or(u8::MAX, |fish| fish as u8)]);
            hash.update(&task.farm.map_or(u32::MAX, |farm| farm.0).to_le_bytes());
            hash.update(
                &task
                    .animal
                    .map_or(u64::MAX, |animal| u64::from(animal.0))
                    .to_le_bytes(),
            );
            if task.animal.is_some() {
                hash.update(&[task.carcass_kind.map_or(u8::MAX, |kind| kind as u8)]);
            }
            hash.update(&task.tile.x.to_le_bytes());
            hash.update(&task.tile.y.to_le_bytes());
            hash.update(&[
                task.kind as u8,
                task.phase as u8,
                task.approach_failures,
                task.approach_backoff,
                task.repick_backoff,
                u8::from(task.crowded),
            ]);
            hash.update(&task.credits_at(tick).to_le_bytes());
            match task.dropoff {
                Some(id) => {
                    hash.update(&[1]);
                    hash.update(&id.0.to_le_bytes());
                }
                None => {
                    hash.update(&[0]);
                }
            }
            if let Some(id) = task.ordered_dropoff {
                hash.update(&id.0.to_le_bytes());
            }
            match task.return_target {
                Some(tile) => {
                    hash.update(&[1]);
                    hash.update(&tile.x.to_le_bytes());
                    hash.update(&tile.y.to_le_bytes());
                }
                None => {
                    hash.update(&[0]);
                }
            }
            match task.work_position {
                Some(at) => {
                    hash.update(&[1]);
                    hash.update(&at.x.to_le_bytes());
                    hash.update(&at.y.to_le_bytes());
                }
                None => {
                    hash.update(&[0]);
                }
            }
            if let Some(trip) = task.remote {
                hash.update(b"remote trip\0");
                hash.update(&trip.due.to_le_bytes());
                hash.update(&[u8::from(trip.first_delivery)]);
                if trip.short > 0 {
                    hash.update(b"short load\0");
                    hash.update(&trip.short.to_le_bytes());
                }
            }
            hash.update(&(task.failed_dropoffs.len() as u64).to_le_bytes());
            for tile in &task.failed_dropoffs {
                hash.update(&tile.x.to_le_bytes());
                hash.update(&tile.y.to_le_bytes());
            }
            hash.update(&task.retry_tick.to_le_bytes());
        }
        hash.update(&(self.builders.len() as u64).to_le_bytes());
        for (id, task) in &self.builders {
            hash.update(&id.0.to_le_bytes());
            hash.update(&task.building.0.to_le_bytes());
            hash.update(&[task.attempts]);
            hash.update(&(task.queue.len() as u64).to_le_bytes());
            for target in &task.queue {
                hash.update(&target.0.to_le_bytes());
            }
            if task.works_repair {
                hash.update(b"works-repair");
            }
        }
        // Footprints are already hashed as buildings; depletion notifications
        // are a one-tick adapter outbox and do not affect authoritative rules.
    }
}
