//! Queue clocks use the last completed phase, preserving reads before training.
use crate::game_world::visibility::TileHasher;
use crate::game_world::{IdList, IdMap, IdTree};
use crate::{GameBuilding, GameWorld};
use aoe_core::{EntityId, PlayerId, TileCoord};
use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::BuildHasherDefault;

mod events;
mod scheduling;

#[derive(Clone, Copy, Debug)]
pub(super) struct Clock {
    since: u64,
    until: Option<u64>,
    running: bool,
    /// Works on even ticks only (`queue_is_slow`).
    slow: bool,
    #[cfg(test)]
    input: (u8, u64, u64),
    population: Option<bool>,
}

#[derive(Debug, Default)]
pub(crate) struct WorkClock {
    pub(crate) awake: IdTree,
    clocks: IdMap<Clock>,
    due: BTreeSet<(u64, EntityId)>,
    pub(crate) tick: u64,
}

impl WorkClock {
    /// The tick at which `work` more ticks of progress are done.
    pub(super) fn finish(now: u64, work: u64, slow: bool) -> u64 {
        if slow {
            (now / 2).saturating_add(work).saturating_mul(2)
        } else {
            now.saturating_add(work)
        }
    }

    fn remove(&mut self, id: EntityId) {
        if let Some(clock) = self.clocks.remove(&id)
            && let Some(until) = clock.until
        {
            self.due.remove(&(until, id));
        }
    }

    fn insert(&mut self, id: EntityId, clock: Clock) {
        self.remove(id);
        self.awake.remove(&id);
        if let Some(until) = clock.until {
            self.due.insert((until, id));
        }
        self.clocks.insert(id, clock);
    }

    fn elapsed(&self, id: EntityId, now: u64) -> u64 {
        self.clocks.get(&id).map_or(0, |clock| {
            if !clock.running {
                0
            } else if clock.slow {
                (now / 2).saturating_sub(clock.since / 2)
            } else {
                now.saturating_sub(clock.since)
            }
        })
    }

    fn progressing(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.clocks
            .iter()
            .filter(|(_, clock)| clock.running)
            .map(|(id, _)| *id)
    }
}

#[derive(Debug, Default)]
pub(crate) struct QueueTimers {
    pub(crate) training: WorkClock,
    pub(crate) research: WorkClock,
    /// During training, lower ids have already received this tick's credit.
    pub(crate) cursor: Option<EntityId>,
    players: BTreeMap<PlayerId, IdList>,
    exits: HashMap<TileCoord, IdList, BuildHasherDefault<TileHasher>>,
    subscribed: IdMap<Vec<TileCoord>>,
}

impl QueueTimers {
    pub(crate) fn register_training(&mut self, id: EntityId, player: PlayerId) {
        self.players.entry(player).or_default().insert(id);
    }

    pub(crate) fn unregister_training(&mut self, id: EntityId, player: PlayerId) {
        if let Some(ids) = self.players.get_mut(&player) {
            ids.remove(&id);
            if ids.is_empty() {
                self.players.remove(&player);
            }
        }
    }

    pub(crate) fn project<'a>(&self, mut b: Cow<'a, GameBuilding>) -> Cow<'a, GameBuilding> {
        // Nothing queued or researched: nothing to bring up to date.
        if b.production_queue.is_empty() {
            return b;
        }
        let train = self.training.elapsed(b.id, self.training.tick);
        let research = self.research.elapsed(b.id, self.research.tick);
        if train > 0
            && let Some(entry) = b.to_mut().training_head_mut()
        {
            entry.progress_ticks = entry
                .progress_ticks
                .saturating_add(train)
                .min(entry.total_ticks);
        }
        if research > 0
            && let Some(entry) = b.to_mut().research_head_mut()
        {
            entry.progress_ticks = entry
                .progress_ticks
                .saturating_add(research)
                .min(entry.total_ticks);
        }
        b
    }

    pub(crate) fn progressing(&self) -> impl Iterator<Item = EntityId> + '_ {
        self.training
            .progressing()
            .chain(self.research.progressing())
    }

    fn unsubscribe(&mut self, id: EntityId) {
        if let Some(tiles) = self.subscribed.remove(&id) {
            for tile in tiles {
                if let Some(ids) = self.exits.get_mut(&tile) {
                    ids.remove(&id);
                    if ids.is_empty() {
                        self.exits.remove(&tile);
                    }
                }
            }
        }
    }
}

impl GameWorld {
    pub(crate) fn training_has_population(&self, player: aoe_core::PlayerId) -> bool {
        self.economy
            .players
            .get(&player)
            .is_some_and(|p| p.population_used < p.population_cap)
    }
}

impl QueueTimers {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{hash, set, tree, vector};
        let clock =
            |c: &WorkClock| c.awake.storage_bytes() + c.clocks.storage_bytes() + set(&c.due);
        clock(&self.training)
            + clock(&self.research)
            + tree(&self.players)
            + self
                .players
                .values()
                .map(IdList::storage_bytes)
                .sum::<usize>()
            + hash(&self.exits)
            + self
                .exits
                .values()
                .map(IdList::storage_bytes)
                .sum::<usize>()
            + self.subscribed.storage_bytes()
            + self.subscribed.values().map(vector).sum::<usize>()
    }
}
