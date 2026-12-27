//! A published sighting can outlive sight or the building itself. Share its
//! record with the live index until a write, keeping ID-ordered queries and
//! the publication boundary even when a write and a read share a tick.
use super::{EntityId, GameBuilding, IdMap};
use std::ops::Index;
use std::sync::Arc;

#[derive(Debug, Default)]
pub(crate) struct Buildings(IdMap<Arc<GameBuilding>>);

impl Buildings {
    pub(crate) fn len(&self) -> usize {
        self.0.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn contains_key(&self, id: &EntityId) -> bool {
        self.0.contains_key(id)
    }

    pub(crate) fn get(&self, id: &EntityId) -> Option<&GameBuilding> {
        self.shared(id).map(Arc::as_ref)
    }

    pub(crate) fn shared(&self, id: &EntityId) -> Option<&Arc<GameBuilding>> {
        self.0.get(id)
    }

    pub(crate) fn get_mut(&mut self, id: &EntityId) -> Option<&mut GameBuilding> {
        self.0.get_mut(id).map(Arc::make_mut)
    }

    pub(crate) fn insert(&mut self, id: EntityId, building: GameBuilding) {
        self.0.insert(id, Arc::new(building));
    }

    pub(crate) fn remove(&mut self, id: &EntityId) -> Option<GameBuilding> {
        self.0.remove(id).map(Arc::unwrap_or_clone)
    }

    pub(crate) fn keys(
        &self,
    ) -> impl DoubleEndedIterator<Item = &EntityId> + ExactSizeIterator + Clone {
        self.0.keys()
    }

    pub(crate) fn values(
        &self,
    ) -> impl DoubleEndedIterator<Item = &GameBuilding> + ExactSizeIterator + Clone {
        self.0.values().map(Arc::as_ref)
    }

    #[track_caller]
    pub(crate) fn par_filter_map<R: Send>(
        &self,
        f: impl Fn(EntityId, &GameBuilding) -> Option<R> + Sync + Send,
    ) -> Vec<R> {
        self.0.par_filter_map(|id, b| f(id, b))
    }

    pub(crate) fn storage_bytes(&self) -> usize {
        self.0.storage_bytes() + self.0.len() * (size_of::<GameBuilding>() + 2 * size_of::<usize>())
    }
}

impl Index<&EntityId> for Buildings {
    type Output = GameBuilding;

    fn index(&self, id: &EntityId) -> &GameBuilding {
        &self.0[id]
    }
}
