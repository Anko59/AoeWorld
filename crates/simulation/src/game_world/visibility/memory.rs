//! Building memory refreshed by events. A watcher's remembered snapshot can
//! only differ from the live building after the building changed or the
//! watcher began to see it, so only those buildings are compared: every
//! mutable building access goes through [`GameWorld::building_mut`] (or marks
//! the id itself), and a watch gain marks its building. No tick clones or
//! compares every watched building any more.
use super::PlayerVision;
use crate::game_world::{IdList, parallel};
use crate::{GameBuilding, GameWorld};
use aoe_core::{EntityId, PlayerId};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::sync::Arc;

/// Changed buildings from which on players remember them side by side; fewer
/// cost less than handing them to the workers.
const SIDE_BY_SIDE: usize = 64;

impl GameWorld {
    /// Authoritative last observations, including buildings destroyed unseen.
    pub fn known_buildings(&self, player: PlayerId) -> Vec<GameBuilding> {
        if self.vision.disabled {
            return self
                .buildings()
                .filter(|b| !b.is_unstarted() || b.player == player)
                .map(|b| b.into_owned())
                .collect();
        }
        // The owner of a building and whoever sees it watch it, and a watched
        // building's memory is current after every tick. Only the buildings
        // changed since then are read again.
        let mut known: Vec<GameBuilding> = self
            .vision
            .players
            .get(&player)
            .into_iter()
            .flat_map(|vision| vision.remembered.values().map(Arc::as_ref).cloned())
            .collect();
        for &id in &self.vision.dirty_buildings {
            let Some(building) = self.current_sighting(player, id) else {
                continue;
            };
            match known.binary_search_by_key(&id, |b| b.id) {
                Ok(at) => known[at] = building.into_owned(),
                Err(at) => known.insert(at, building.into_owned()),
            }
        }
        known
    }

    /// A change that the player is entitled to see before memory catches up.
    pub(super) fn current_sighting(
        &self,
        player: PlayerId,
        id: EntityId,
    ) -> Option<std::borrow::Cow<'_, GameBuilding>> {
        let watchers = &self.vision.building_watchers.get(&id)?.watchers;
        if !watchers.contains(&player) {
            return None;
        }
        self.building(id)
            .filter(|b| b.player == player || !b.is_unstarted())
    }

    /// What `player` remembers of a building: its last observation.
    pub fn remembered_building(&self, player: PlayerId, id: EntityId) -> Option<&GameBuilding> {
        self.vision
            .players
            .get(&player)?
            .remembered
            .get(&id)
            .map(Arc::as_ref)
    }

    /// `take_remembered_building_changes` for the players `take` accepts;
    /// the others keep theirs for a later call.
    pub fn take_remembered_building_changes_of(
        &mut self,
        take: impl Fn(PlayerId) -> bool,
    ) -> BTreeMap<PlayerId, IdList> {
        self.vision
            .players
            .iter_mut()
            .filter(|(player, vision)| take(**player) && !vision.changed.is_empty())
            .map(|(player, vision)| (*player, std::mem::take(&mut vision.changed)))
            .collect()
    }

    /// Takes, per player, the buildings whose memory changed since the last
    /// call, in id order. A consumer that tracks `remembered_building` per
    /// player needs to look at no other building.
    pub fn take_remembered_building_changes(&mut self) -> BTreeMap<PlayerId, IdList> {
        self.vision
            .players
            .iter_mut()
            .filter(|(_, vision)| !vision.changed.is_empty())
            .map(|(player, vision)| (*player, std::mem::take(&mut vision.changed)))
            .collect()
    }

    /// Keeps (or stops keeping) the changes of every building for viewers that
    /// see everything. It changes nothing a player or the simulation knows.
    pub fn track_all_buildings(&mut self, track: bool) {
        if track != self.vision.all_changed.is_some() {
            self.vision.all_changed = track.then(IdList::new);
        }
    }

    /// Whether the changes of every building are being kept.
    pub fn tracks_all_buildings(&self) -> bool {
        self.vision.all_changed.is_some()
    }

    /// The buildings that changed, appeared or fell since the last call.
    pub fn take_all_building_changes(&mut self) -> IdList {
        self.vision
            .all_changed
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    /// The one mutable path to a building: the change reaches the memory of
    /// every player watching it at the next refresh.
    pub(crate) fn building_mut(&mut self, id: EntityId) -> Option<&mut GameBuilding> {
        self.wake_construction(id);
        self.wake_queues(id);
        self.wake_garrison(id);
        let building = self.economy.buildings.get_mut(&id)?;
        self.vision.dirty_buildings.insert(id);
        Some(building)
    }

    /// Marks a building whose fields were changed without [`Self::building_mut`].
    pub(crate) fn mark_building_changed(&mut self, id: EntityId) {
        if self.economy.buildings.contains_key(&id) {
            self.vision.dirty_buildings.insert(id);
        }
    }

    /// Marks every building: restores and fog rebuilds re-derive all memory.
    pub(crate) fn mark_all_buildings_changed(&mut self) {
        self.vision
            .dirty_buildings
            .extend(self.economy.buildings.keys().copied());
    }

    /// Copies each changed or newly watched building into the memory of the
    /// players watching it. Returns the buildings visited.
    pub(crate) fn remember_visible_buildings(&mut self) -> usize {
        // Progress changes the externally observed snapshot on every tick even
        // while the crew sleeps. Visit sites for publication, never workers.
        self.vision
            .dirty_buildings
            .extend(self.economy.construction.progressing());
        self.vision
            .dirty_buildings
            .extend(self.economy.queues.progressing());
        let visited = self.remember_changed_buildings();
        // Without fog nothing is remembered; turning it back on rebuilds.
        #[cfg(test)]
        if !self.vision.disabled {
            self.assert_building_memory_current();
        }
        visited
    }

    /// Publishes only the buildings marked changed: a removal or an
    /// insertion between two ticks. Sites and queues in progress wait for
    /// the tick's own [`Self::remember_visible_buildings`], so memory is
    /// current only after that one.
    pub(crate) fn remember_changed_buildings(&mut self) -> usize {
        let dirty = std::mem::take(&mut self.vision.dirty_buildings);
        if let Some(all) = &mut self.vision.all_changed {
            all.extend(&dirty);
        }
        if self.vision.disabled {
            return 0;
        }
        let visited = dirty.len();
        let mut watched = BTreeMap::<PlayerId, Vec<EntityId>>::new();
        for id in dirty {
            let watchers = self.vision.building_watchers.get(&id);
            for &player in watchers.into_iter().flat_map(|w| w.watchers.iter()) {
                watched.entry(player).or_default().push(id);
            }
        }
        let economy = &self.economy;
        let remember = |(vision, ids): &mut (&mut PlayerVision, Vec<EntityId>)| {
            for id in ids.iter() {
                let Some(building) = economy.buildings.shared(id) else {
                    continue;
                };
                let now = economy
                    .queues
                    .project(economy.construction.project(building));
                use std::collections::btree_map::Entry;
                let entry = vision.remembered.entry(*id);
                if let Entry::Occupied(held) = &entry
                    && held.get().as_ref() == now.as_ref()
                {
                    continue;
                }
                // Static sites share the live record. Farms, projected
                // progress and active queues change often: keep their
                // private buffer and overwrite it without detaching the
                // live building at every update.
                let shared = matches!(now, Cow::Borrowed(_))
                    && now.is_complete()
                    && now.food_remaining.is_none()
                    && now.production_queue.is_empty();
                let snapshot = |now: Cow<'_, GameBuilding>| {
                    if shared {
                        building.clone()
                    } else {
                        Arc::new(now.into_owned())
                    }
                };
                match entry {
                    Entry::Occupied(mut held) => {
                        if !shared && let Some(record) = Arc::get_mut(held.get_mut()) {
                            *record = now.into_owned();
                        } else {
                            held.insert(snapshot(now));
                        }
                    }
                    Entry::Vacant(slot) => {
                        slot.insert(snapshot(now));
                    }
                }
                vision.changed.insert(*id);
            }
        };
        // Each player writes only its own memory, so they go side by side.
        let mut memories: Vec<_> = self
            .vision
            .players
            .iter_mut()
            .filter_map(|(player, vision)| Some((vision, watched.remove(player)?)))
            .collect();
        if visited < SIDE_BY_SIDE {
            memories.iter_mut().for_each(remember);
        } else {
            parallel::par_each_mut(&mut memories, remember);
        }
        visited
    }

    /// Test oracle: the full pass this replaced would find nothing to copy.
    #[cfg(test)]
    fn assert_building_memory_current(&self) {
        for (id, watched) in &self.vision.building_watchers {
            let Some(building) = self.economy.buildings.get(id) else {
                continue;
            };
            let building = self
                .economy
                .queues
                .project(self.economy.construction.project(building));
            for player in watched.watchers.iter() {
                if let Some(vision) = self.vision.players.get(player) {
                    assert_eq!(
                        vision.remembered.get(id).map(Arc::as_ref),
                        Some(building.as_ref()),
                        "building {id:?} changed without building_mut (player {player:?})"
                    );
                }
            }
        }
    }
}
