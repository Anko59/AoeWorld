//! Last-seen actor positions for rendering. Authoritative view data still
//! drives picking, orders, selection and placement.
use crate::fog::Fog;
use aoe_core::{EntityId, TileCoord, WorldPosition};
use aoe_protocol::{AnimalState, AnimalTask, GroundRelic};
use std::collections::BTreeMap;

pub(crate) trait Contact: Copy {
    const LIMIT: usize;
    fn id(self) -> EntityId;
    fn position(self) -> WorldPosition;
    fn remember(self) -> Option<Self>;
}

impl Contact for AnimalState {
    const LIMIT: usize = aoe_protocol::MAX_ANIMALS;
    fn id(self) -> EntityId {
        self.id
    }
    fn position(self) -> WorldPosition {
        self.position
    }
    fn remember(mut self) -> Option<Self> {
        self.moving = false;
        self.target = None;
        if self.hp > 0 {
            self.task = AnimalTask::Idle;
        }
        (self.hp > 0 || self.food_remaining > 0).then_some(self)
    }
}

impl Contact for GroundRelic {
    const LIMIT: usize = aoe_protocol::MAX_RELICS;
    fn id(self) -> EntityId {
        self.id
    }
    fn position(self) -> WorldPosition {
        self.position
    }
    fn remember(self) -> Option<Self> {
        Some(self)
    }
}

pub(crate) struct Sightings<T>(BTreeMap<EntityId, T>);

impl<T> Default for Sightings<T> {
    fn default() -> Self {
        Self(BTreeMap::new())
    }
}

impl<T: Contact> Sightings<T> {
    pub(crate) fn observe(&mut self, live: &[T]) {
        for &contact in live {
            if let Some(record) = contact.remember() {
                if self.0.len() == T::LIMIT && !self.0.contains_key(&contact.id()) {
                    self.0.pop_first();
                }
                self.0.insert(contact.id(), record);
            } else {
                self.0.remove(&contact.id());
            }
        }
    }

    pub(crate) fn refute(&mut self, fog: &Fog, revision: u64, live: &[T]) {
        self.0.retain(|&id, entry| {
            !fog.visible_at(revision, entry.position().tile_floor())
                || live.binary_search_by_key(&id, |value| value.id()).is_ok()
        });
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = T> {
        self.0.values().copied()
    }

    pub(crate) fn hidden<'a>(
        &'a self,
        fog: &'a Fog,
        live: &'a [T],
    ) -> impl Iterator<Item = T> + 'a {
        self.entries().filter(move |entry| {
            let TileCoord { x, y } = entry.position().tile_floor();
            fog.state([x, y]) == 1
                && live
                    .binary_search_by_key(&entry.id(), |value| value.id())
                    .is_err()
        })
    }
}

#[cfg(test)]
mod tests;
