//! Writers materialize queue progress before changing its inputs.
use super::*;
use aoe_core::{PlayerId, TileRect};

impl GameWorld {
    pub(crate) fn wake_queues(&mut self, id: EntityId) {
        let timers = &mut self.economy.queues;
        let train_tick =
            timers.training.tick + u64::from(timers.cursor.is_some_and(|cursor| id < cursor));
        let train = timers.training.elapsed(id, train_tick);
        let research = timers.research.elapsed(id, timers.research.tick);
        timers.training.remove(id);
        timers.research.remove(id);
        timers.unsubscribe(id);
        if let Some(b) = self.economy.buildings.get_mut(&id) {
            if self.economy.active_training.contains(&id)
                && let Some(entry) = b.training_head_mut()
            {
                entry.progress_ticks = entry
                    .progress_ticks
                    .saturating_add(train)
                    .min(entry.total_ticks);
                timers.training.awake.insert(id);
            }
            if self.economy.active_research.contains(&id)
                && let Some(entry) = b.research_head_mut()
            {
                entry.progress_ticks = entry
                    .progress_ticks
                    .saturating_add(research)
                    .min(entry.total_ticks);
                timers.research.awake.insert(id);
            }
            if train > 0 || research > 0 {
                self.mark_building_changed(id);
            }
        }
    }

    pub(crate) fn forget_queues(&mut self, id: EntityId) {
        if let Some(building) = self.economy.buildings.get(&id) {
            let player = building.player;
            let kinds: Vec<_> = building
                .production_queue
                .iter()
                .map(|entry| entry.kind)
                .collect();
            for kind in kinds {
                self.release_production_reservation(player, kind);
            }
        }
        self.stop_production_head(id);
    }

    pub(crate) fn stop_production_head(&mut self, id: EntityId) {
        self.economy.active_training.remove(&id);
        self.economy.active_research.remove(&id);
        let timers = &mut self.economy.queues;
        if let Some(b) = self.economy.buildings.get(&id) {
            timers.unregister_training(id, b.player);
        }
        timers.training.remove(id);
        timers.research.remove(id);
        timers.training.awake.remove(&id);
        timers.research.awake.remove(&id);
        timers.unsubscribe(id);
    }

    pub(crate) fn wake_player_training(&mut self, player: PlayerId) {
        // No queue sleeps before the first tick: restoring a unit must not
        // copy and walk its owner's whole list of busy buildings. In play
        // some queue nearly always sleeps, so this rarely returns there.
        if self.economy.queues.training.clocks.is_empty() {
            return;
        }
        let population = self.training_has_population(player);
        let ids = self
            .economy
            .queues
            .players
            .get(&player)
            .cloned()
            .unwrap_or_default();
        self.economy.note_training_reads(ids.len());
        for id in ids {
            // The step reads availability, not the population count. Waking
            // an unchanged later-id queue during training would remove its
            // clock after the awake snapshot and lose this tick's credit.
            if self
                .economy
                .queues
                .training
                .clocks
                .get(&id)
                .is_some_and(|clock| clock.population != Some(population))
            {
                self.wake_queues(id);
            }
        }
    }

    pub(crate) fn wake_queue_exits(&mut self, tile: TileCoord) {
        let Some(ids) = self.economy.queues.exits.get(&tile).cloned() else {
            return;
        };
        for id in ids {
            self.wake_queues(id);
        }
    }

    pub(crate) fn wake_queue_ground(&mut self, rect: TileRect) {
        let exits = &self.economy.queues.exits;
        if exits.is_empty() {
            return;
        }
        let count = i64::from(rect.width()) * i64::from(rect.height());
        let mut ids = BTreeSet::new();
        // A tree or a farm only touches a few possible exits. Preserve
        // sort order and de-duplicate buildings watching multiple tiles.
        if count <= exits.len() as i64 {
            for y in rect.min.y..rect.max.y {
                for x in rect.min.x..rect.max.x {
                    if let Some(waiting) = exits.get(&aoe_core::TileCoord::new(x, y)) {
                        ids.extend(waiting.iter().copied());
                    }
                }
            }
        } else {
            for (&tile, waiting) in exits {
                if rect.contains(tile) {
                    ids.extend(waiting.iter().copied());
                }
            }
        }
        for id in ids {
            self.wake_queues(id);
        }
    }

    pub(crate) fn begin_queues(&mut self, training: bool) -> Vec<EntityId> {
        let (clocks, active) = if training {
            (&self.economy.queues.training, &self.economy.active_training)
        } else {
            (&self.economy.queues.research, &self.economy.active_research)
        };
        let ids = if self.economy.no_sleep {
            // A stopped clock with a deadline represents the retry rule
            // itself. Only advancing work can be materialized early.
            active
                .iter()
                .copied()
                .filter(|id| {
                    !clocks.clocks.get(id).is_some_and(|clock| {
                        !clock.running && clock.until.is_some_and(|until| until > self.tick.0)
                    })
                })
                .collect::<Vec<_>>()
        } else {
            clocks
                .due
                .range(..=(self.tick.0, EntityId(u32::MAX)))
                .map(|(_, id)| *id)
                .collect()
        };
        for id in ids {
            self.wake_queues(id);
        }
        #[cfg(test)]
        self.assert_queue_dozers(training);
        let clocks = if training {
            &self.economy.queues.training
        } else {
            &self.economy.queues.research
        };
        clocks.awake.iter().copied().collect()
    }
}
