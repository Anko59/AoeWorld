//! Active formations take movement and combat turns in carrier order. A
//! parked formation retains its order and slots, but only its subscriptions
//! are reachable from the events that can make it active again.
use super::*;
use std::collections::BTreeSet;

#[derive(Debug, Default)]
pub(crate) struct Formations {
    pub(in crate::game_world::formation) active: BTreeMap<EntityId, Group>,
    inactive: BTreeMap<EntityId, Inactive>,
    by_chunk: BTreeMap<ChunkCoord, BTreeSet<(PlayerId, EntityId)>>,
    pub(crate) waiting: IdSet,
    pub(super) woken_waiters: Vec<EntityId>,
    pub(super) parked_total: u64,
}

/// Where a group taken by `Formations::take` stood.
pub(crate) struct Place(Option<Option<Watch>>);

#[derive(Debug)]
struct Inactive {
    group: Group,
    watch: Option<Watch>,
}

#[derive(Debug)]
pub(in crate::game_world::formation::steering) struct Watch {
    pub(super) owner: PlayerId,
    pub(super) chunks: BTreeSet<ChunkCoord>,
}

impl Formations {
    pub(crate) fn len(&self) -> usize {
        self.active.len() + self.inactive.len()
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.active.is_empty() && self.inactive.is_empty()
    }

    pub(crate) fn get(&self, id: &EntityId) -> Option<&Group> {
        self.active
            .get(id)
            .or_else(|| self.inactive.get(id).map(|g| &g.group))
    }

    pub(crate) fn get_mut(&mut self, id: &EntityId) -> Option<&mut Group> {
        self.active
            .get_mut(id)
            .or_else(|| self.inactive.get_mut(id).map(|g| &mut g.group))
    }

    /// Waiting carriers still owe a route. Parked final slots are placement
    /// work after the navigation order has completed.
    pub(in crate::game_world::formation) fn with_movement_goal(
        &self,
        id: EntityId,
    ) -> Option<&Group> {
        self.active.get(&id).or_else(|| {
            self.inactive
                .get(&id)
                .filter(|_| self.waiting.contains(id))
                .map(|formation| &formation.group)
        })
    }

    pub(crate) fn contains_key(&self, id: &EntityId) -> bool {
        self.get(id).is_some()
    }

    pub(crate) fn insert(&mut self, id: EntityId, group: Group) {
        debug_assert!(!self.contains_key(&id));
        if group.settled {
            self.inactive.insert(id, Inactive { group, watch: None });
        } else {
            self.active.insert(id, group);
        }
    }

    /// Takes a group out for a moment; `put` sets it back where it stood,
    /// parked with the same watch or active. The watch's chunk entries stay.
    pub(crate) fn take(&mut self, id: &EntityId) -> Option<(Group, Place)> {
        if let Some(group) = self.active.remove(id) {
            return Some((group, Place(None)));
        }
        let Inactive { group, watch } = self.inactive.remove(id)?;
        Some((group, Place(Some(watch))))
    }

    pub(crate) fn put(&mut self, id: EntityId, group: Group, place: Place) {
        match place.0 {
            None => self.insert(id, group),
            Some(watch) => {
                self.inactive.insert(id, Inactive { group, watch });
            }
        }
    }

    pub(crate) fn remove(&mut self, id: &EntityId) -> Option<Group> {
        if let Some(group) = self.active.remove(id) {
            return Some(group);
        }
        let Inactive { group, watch } = self.inactive.remove(id)?;
        if let Some(Watch { owner, chunks }) = watch {
            self.waiting.remove(*id);
            for chunk in chunks {
                if let std::collections::btree_map::Entry::Occupied(mut bucket) =
                    self.by_chunk.entry(chunk)
                {
                    bucket.get_mut().remove(&(owner, *id));
                    if bucket.get().is_empty() {
                        bucket.remove();
                    }
                }
            }
        }
        Some(group)
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&EntityId, &Group)> {
        let mut active = self.active.iter().peekable();
        let mut inactive = self
            .inactive
            .iter()
            .map(|(id, g)| (id, &g.group))
            .peekable();
        std::iter::from_fn(move || {
            if let Some((id, _)) = active.peek()
                && inactive.peek().is_none_or(|(other, _)| id < other)
            {
                active.next()
            } else {
                inactive.next()
            }
        })
    }

    #[cfg(test)]
    pub(crate) fn keys(&self) -> impl Iterator<Item = &EntityId> {
        self.iter().map(|(id, _)| id)
    }

    /// `park` for a riding group between its turns: not counted as parked
    /// (the `formations_parked` row counts groups parked for good reason).
    pub(super) fn park_riding(&mut self, id: EntityId, watch: Watch) {
        self.park(id, watch, false);
        self.parked_total -= 1;
    }

    pub(super) fn park(&mut self, id: EntityId, watch: Watch, waiting: bool) {
        let Some(group) = self.active.remove(&id) else {
            return;
        };
        for &chunk in &watch.chunks {
            self.by_chunk
                .entry(chunk)
                .or_default()
                .insert((watch.owner, id));
        }
        self.inactive.insert(
            id,
            Inactive {
                group,
                watch: Some(watch),
            },
        );
        if waiting {
            self.waiting.insert(id);
        }
        self.parked_total += 1;
    }

    pub(in crate::game_world::formation) fn is_parked(&self, id: &EntityId) -> bool {
        self.inactive.get(id).is_some_and(|g| g.watch.is_some())
    }

    /// True if waking also puts a route back in the mover rotation.
    pub(super) fn wake(&mut self, id: EntityId) -> bool {
        if !self.is_parked(&id) {
            return false;
        }
        let waiting = self.waiting.contains(id);
        let Some(group) = self.remove(&id) else {
            return false;
        };
        if waiting {
            self.woken_waiters.push(id);
        }
        self.active.insert(id, group);
        waiting
    }

    pub(super) fn watched_in(
        &self,
        chunk: ChunkCoord,
    ) -> impl Iterator<Item = (PlayerId, EntityId)> + '_ {
        self.by_chunk.get(&chunk).into_iter().flatten().copied()
    }

    pub(super) fn parked(&self) -> impl Iterator<Item = (PlayerId, EntityId)> + '_ {
        self.inactive
            .iter()
            .filter_map(|(&id, g)| Some((g.watch.as_ref()?.owner, id)))
    }

    pub(super) fn has_parked(&self) -> bool {
        !self.by_chunk.is_empty()
    }
}

impl std::ops::Index<&EntityId> for Formations {
    type Output = Group;

    fn index(&self, id: &EntityId) -> &Group {
        self.active
            .get(id)
            .unwrap_or_else(|| &self.inactive[id].group)
    }
}
