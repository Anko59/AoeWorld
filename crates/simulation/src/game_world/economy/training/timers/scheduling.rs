//! Running queues wake at completion; blocked queues subscribe to their inputs.
use super::*;

impl GameWorld {
    #[cfg(test)]
    fn training_exit_available(&self, b: &GameBuilding) -> bool {
        let Some(entry) = b.training_head() else {
            return false;
        };
        super::super::super::placement::perimeter(b.footprint)
            .into_iter()
            .any(|tile| {
                self.unit_tile_passable(entry.kind.unit().expect("training head"), tile, &|| false)
                    .unwrap_or(false)
                    && !self.economy.blocked_tiles.contains(&tile)
                    && !self
                        .units()
                        .any(|u| !self.embarked(u.id) && u.position.tile_floor() == tile)
            })
    }

    pub(crate) fn sleep_training(&mut self, id: EntityId, exits: bool) {
        self.schedule_training(id, exits, None);
    }

    /// A free exit on the wrong side can become usable without anything
    /// on the perimeter changing (a gate opens, the Captain moves or dies).
    /// Only these completed queues retry once a game second.
    pub(in crate::game_world::economy::training) fn retry_split_exit(&mut self, id: EntityId) {
        self.schedule_training(
            id,
            false,
            Some(self.tick.0 + u64::from(self.config.tick_hz)),
        );
    }

    fn schedule_training(&mut self, id: EntityId, exits: bool, retry: Option<u64>) {
        if self.economy.no_sleep && retry.is_none() {
            return;
        }
        let Some(b) = self.economy.buildings.get(&id) else {
            return;
        };
        let Some(entry) = b.training_head() else {
            return;
        };
        let population = self.training_has_population(b.player);
        if !population {
            self.route_metrics.population_stalls += 1;
        }
        let remaining = entry.total_ticks.saturating_sub(entry.progress_ticks);
        let running = population && remaining > 0;
        let slow = self.queue_is_slow(b);
        let tiles = if exits {
            super::super::super::placement::perimeter(b.footprint)
        } else {
            Vec::new()
        };
        let clock = Clock {
            since: self.tick.0,
            until: retry
                .or_else(|| running.then(|| WorkClock::finish(self.tick.0, remaining, slow))),
            running,
            slow,
            #[cfg(test)]
            input: (
                entry.kind.unit().expect("training head") as u8,
                entry.progress_ticks,
                entry.total_ticks,
            ),
            population: Some(population),
        };
        self.economy.queues.training.insert(id, clock);
        if exits {
            self.economy.queues.unsubscribe(id);
            for &tile in &tiles {
                self.economy
                    .queues
                    .exits
                    .entry(tile)
                    .or_default()
                    .insert(id);
            }
            self.economy.queues.subscribed.insert(id, tiles);
        }
    }

    pub(crate) fn sleep_research(&mut self, id: EntityId) {
        if self.economy.no_sleep {
            return;
        }
        let Some(b) = self.economy.buildings.get(&id) else {
            return;
        };
        let Some(entry) = b.research_head() else {
            return;
        };
        let slow = self.queue_is_slow(b);
        let clock = Clock {
            since: self.tick.0,
            until: Some(WorkClock::finish(
                self.tick.0,
                entry
                    .total_ticks
                    .saturating_sub(entry.progress_ticks)
                    .max(1),
                slow,
            )),
            running: true,
            slow,
            #[cfg(test)]
            input: (
                entry.kind.technology().expect("research head") as u8,
                entry.progress_ticks,
                entry.total_ticks,
            ),
            population: None,
        };
        self.economy.queues.research.insert(id, clock);
    }

    #[cfg(test)]
    pub(crate) fn assert_queue_dozers(&self, training: bool) {
        let clocks = if training {
            &self.economy.queues.training
        } else {
            &self.economy.queues.research
        };
        for (id, clock) in &clocks.clocks {
            let b = &self.economy.buildings[id];
            let input = if training {
                b.training_head().map(|e| {
                    (
                        e.kind.unit().expect("training head") as u8,
                        e.progress_ticks,
                        e.total_ticks,
                    )
                })
            } else {
                b.research_head().map(|e| {
                    (
                        e.kind.technology().expect("research head") as u8,
                        e.progress_ticks,
                        e.total_ticks,
                    )
                })
            };
            assert_eq!(input, Some(clock.input), "missed wake: queue {id:?}");
            assert_eq!(
                self.queue_is_slow(b),
                clock.slow,
                "missed wake: queue pace {id:?}"
            );
            if let Some(population) = clock.population {
                assert_eq!(
                    population,
                    self.training_has_population(b.player),
                    "missed wake: queue population {id:?}"
                );
            }
            if training && self.economy.queues.subscribed.contains_key(id) {
                assert!(
                    !self.training_exit_available(b),
                    "missed wake: queue exit {id:?}"
                );
            }
        }
    }
}
