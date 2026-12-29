//! Walking jobs subscribe to movement/contact events, not the gathering loop.
use super::*;
use crate::game_world::{IdList, IdTree, movement_step::CellHasher, visibility::TileHasher};
use aoe_core::TileRect;
use std::collections::{HashMap, HashSet};
use std::hash::BuildHasherDefault;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct Walk {
    until: u64,
    near: Option<TileCoord>,
}

#[derive(Debug, Default)]
pub(super) struct Walks {
    jobs: HashMap<EntityId, Walk, BuildHasherDefault<CellHasher>>,
    tiles: HashMap<TileCoord, IdList, BuildHasherDefault<TileHasher>>,
    notified: IdTree,
    notified_tiles: HashSet<TileCoord, BuildHasherDefault<TileHasher>>,
}

fn contact_tiles(at: TileCoord) -> impl Iterator<Item = TileCoord> {
    (at.y - 2..=at.y + 2)
        .flat_map(move |y| (at.x - 2..=at.x + 2).map(move |x| TileCoord::new(x, y)))
}

impl Walks {
    fn subscribe(&mut self, id: EntityId, at: TileCoord, add: bool) {
        for tile in contact_tiles(at) {
            // A changed subscription must receive the next event even when
            // this tile already notified its previous subscribers.
            self.notified_tiles.remove(&tile);
            if add {
                self.tiles.entry(tile).or_default().insert(id);
            } else if let Some(ids) = self.tiles.get_mut(&tile) {
                ids.remove(&id);
                if ids.is_empty() {
                    self.tiles.remove(&tile);
                }
            }
        }
    }

    pub(super) fn remove(&mut self, id: EntityId) -> Option<u64> {
        let walk = self.jobs.remove(&id)?;
        if let Some(at) = walk.near {
            self.subscribe(id, at, false);
        }
        Some(walk.until)
    }

    fn update(&mut self, id: EntityId, walk: Walk) -> Option<u64> {
        let old = self.jobs.insert(id, walk);
        if old.and_then(|w| w.near) != walk.near {
            if let Some(at) = old.and_then(|w| w.near) {
                self.subscribe(id, at, false);
            }
            if let Some(at) = walk.near {
                self.subscribe(id, at, true);
            }
        }
        old.map(|w| w.until)
    }

    pub(super) fn len(&self) -> usize {
        self.jobs.len()
    }
}

impl Gatherers {
    pub(crate) fn wake_walking(&mut self, id: EntityId) {
        if self.walking(id) {
            self.wake(id);
        }
    }
    pub(super) fn walking(&self, id: EntityId) -> bool {
        self.dozes.walking.jobs.contains_key(&id)
    }

    fn doze_walk(&mut self, id: EntityId, walk: Walk) {
        if self.doze_until(id, walk.until) {
            self.dozes.walking.update(id, walk);
        }
    }

    fn apply_walk_event(&mut self, id: EntityId, plan: Option<Walk>) {
        let Some(walk) = plan else {
            self.wake(id);
            return;
        };
        if self.dozes.walking.jobs.get(&id) != Some(&walk)
            && let Some(old) = self.dozes.walking.update(id, walk)
        {
            self.retime_doze(id, old, walk.until);
        }
    }

    pub(crate) fn notify_walkers_at(&mut self, tile: TileCoord) {
        let walks = &mut self.dozes.walking;
        if let Some(ids) = walks.tiles.get(&tile)
            && walks.notified_tiles.insert(tile)
        {
            walks.notified.extend(ids);
        }
    }

    pub(crate) fn notify_walker_ground(&mut self, area: TileRect) {
        let walks = &mut self.dozes.walking;
        let count = i64::from(area.width()) * i64::from(area.height());
        if count <= walks.tiles.len() as i64 {
            for y in area.min.y..area.max.y {
                for x in area.min.x..area.max.x {
                    if let Some(ids) = walks.tiles.get(&TileCoord::new(x, y)) {
                        walks.notified.extend(ids);
                    }
                }
            }
        } else {
            for (tile, ids) in &walks.tiles {
                if area.contains(*tile) {
                    walks.notified.extend(ids);
                }
            }
        }
    }
}

impl GameWorld {
    fn walker_refines_nearby(&self, index: usize, task: &GatherTask) -> bool {
        let at = self.units[index].state.position.tile_floor();
        task.phase == GatherPhase::Approaching
            && task.crowded
            && task.farm.is_none()
            && task.animal.is_none()
            && task.fish.is_none()
            && at.x.abs_diff(task.tile.x) <= 8
            && at.y.abs_diff(task.tile.y) <= 8
    }

    fn walk_schedule(&self, id: EntityId, index: usize, task: &GatherTask) -> Walk {
        let period = u64::from(self.config.tick_hz).max(1);
        let until = if self.walker_refines_nearby(index, task) {
            let delta = (period - (self.tick.0 + u64::from(id.0)) % period) % period;
            self.tick
                .0
                .saturating_add(if delta == 0 { period } else { delta })
        } else {
            u64::MAX
        };
        // Only walkers already at geometric work contact need neighbour
        // notifications: a distant body cannot change their arrival predicate.
        let near = self
            .gather_contact_geometry(index, task)
            .then_some(self.units[index].state.position.tile_floor());
        Walk { until, near }
    }

    pub(super) fn sleep_walking_gatherer(&mut self, id: EntityId) {
        if self.economy.no_sleep {
            return;
        }
        if let (Some(&index), Some(task)) = (self.lookup.get(&id), self.economy.gatherers.get(&id))
        {
            let walk = self.walk_schedule(id, index, task);
            self.economy.gatherers.doze_walk(id, walk);
        }
    }

    /// Until the first job runs, every event sees the same positions, tasks
    /// and traffic. Read both lists together and check each affected job once.
    /// A walker subscribing to a new tile here is itself in the changed set.
    pub(super) fn wake_changed_gatherers(&mut self, changed: &[EntityId]) {
        use crate::game_world::parallel;
        let late = &self.economy.late_changed;
        let gatherers = &self.economy.gatherers;
        let walks = &gatherers.dozes.walking;
        let parts: Vec<_> = changed.chunks(512).chain(late.chunks(512)).collect();
        let hits = parallel::map_with_grain(&parts, 1, |part| {
            let mut ids = Vec::new();
            let mut tiles = Vec::new();
            for &id in *part {
                if gatherers.contains_key(&id) {
                    ids.push(id);
                }
                if !walks.tiles.is_empty()
                    && let Some(&index) = self.lookup.get(&id)
                {
                    let unit = &self.units[index].state;
                    let at = unit.position.tile_floor();
                    let before = unit.previous_position.tile_floor();
                    if walks.tiles.contains_key(&at) {
                        tiles.push(at);
                    }
                    if before != at && walks.tiles.contains_key(&before) {
                        tiles.push(before);
                    }
                }
            }
            (ids, tiles)
        });
        let mut ids = std::mem::take(&mut self.economy.late_changed);
        ids.clear();
        for (workers, tiles) in hits {
            ids.extend(workers);
            for tile in tiles {
                self.economy.gatherers.notify_walkers_at(tile);
            }
        }
        let walks = &mut self.economy.gatherers.dozes.walking;
        ids.extend(&walks.notified);
        walks.notified.clear();
        walks.notified_tiles.clear();
        ids.sort_unstable();
        ids.dedup();
        let plans = parallel::map_with_grain(&ids, 128, |&id| self.walk_after_event(id));
        for (id, plan) in ids.into_iter().zip(plans) {
            self.economy.gatherers.apply_walk_event(id, plan);
        }
    }

    /// Keep a walking job asleep until contact, failure, termination or
    /// its existing refinement deadline. Never change that deadline for
    /// the sake of batching.
    fn walk_after_event(&self, id: EntityId) -> Option<Walk> {
        let gatherers = &self.economy.gatherers;
        if !gatherers.walking(id) {
            return None;
        }
        let index = *self.lookup.get(&id)?;
        let task = gatherers.get(&id)?;
        let refine = self.walker_refines_nearby(index, task)
            && (self.tick.0 + u64::from(id.0))
                .is_multiple_of(u64::from(self.config.tick_hz).max(1));
        (self.gatherer_walks(index, task) && !refine).then(|| self.walk_schedule(id, index, task))
    }

    pub(super) fn wake_walker_contacts(&mut self) {
        self.economy.gatherers.dozes.walking.notified_tiles.clear();
        for id in std::mem::take(&mut self.economy.gatherers.dozes.walking.notified) {
            let plan = self.walk_after_event(id);
            self.economy.gatherers.apply_walk_event(id, plan);
        }
    }

    #[cfg(test)]
    pub(super) fn assert_walking_dozers(&self) {
        for id in self.economy.gatherers.dozes.walking.jobs.keys() {
            let task = &self.economy.gatherers[id];
            assert!(
                self.lookup
                    .get(id)
                    .is_some_and(|&index| self.gatherer_walks(index, task)),
                "missed wake: walking gatherer {id:?} at tick {}",
                self.tick.0
            );
        }
    }
}

impl Walks {
    pub(super) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::hash;
        hash(&self.jobs)
            + hash(&self.tiles)
            + self.notified.storage_bytes()
            + self.notified_tiles.capacity() * size_of::<TileCoord>()
            + self
                .tiles
                .values()
                .map(|ids| ids.len() * size_of::<EntityId>())
                .sum::<usize>()
    }
}
