//! Active formations take movement and combat turns in carrier order. A
//! parked formation retains its order and slots, but only its subscriptions
//! are reachable from the events that can make it active again.
use super::*;
use crate::game_world::IdMap;
use crate::game_world::visibility::TileHasher;
use std::collections::{BTreeSet, HashMap};
use std::hash::BuildHasherDefault;

// Only point lookups. Each bucket retains canonical (owner, leader) order.
type Subscriptions =
    HashMap<ChunkCoord, BTreeSet<(PlayerId, EntityId)>, BuildHasherDefault<TileHasher>>;

#[derive(Debug, Default)]
pub(crate) struct Formations {
    /// The column's contact subscriptions currently cover these units.
    /// Exact mirror of dozing AI columns, released on every wake or order.
    pub(crate) escorted: crate::game_world::combat::acquisition::marks::Marks,
    pub(crate) column_turn: u64,
    pub(crate) approach_tiles: Option<u32>,
    pub(crate) columns: [u64; 14],
    /// Bodies that have reached a formation landing.
    pub(crate) arrivals: u64,
    pub(crate) assembling: bool,
    /// The own place of the soldier being sent back to it: its order keeps
    /// that very point, where a click means the middle of a tile.
    pub(crate) returning: Option<aoe_core::WorldPosition>,
    pub(in crate::game_world::formation) active: IdMap<Box<Group>>,
    inactive: IdMap<Inactive>,
    by_chunk: Subscriptions,
    pub(crate) waiting: IdSet,
    pub(super) woken_waiters: Vec<EntityId>,
    /// Groups that steer this tick only because it is their turn
    /// (`groups_that_sit_out`): they doze after it (`doze_after_turn`).
    pub(in crate::game_world::formation::steering) on_turn: Vec<EntityId>,
    pub(super) parked_total: u64,
    /// Inactive groups with a watch, whether or not it names a chunk.
    watching: usize,
    /// Groups dozing (`Doze`), with or without a watch.
    dozing: usize,
    /// Orders asleep on the group clock with no pending Mover alarm.
    pub(crate) sleeping_carriers: usize,
}

impl Formations {
    /// The game's march settings, measured on the owner's asia14 save
    /// (12-12): unseen AI columns take a strategic turn every 36 ticks, and
    /// every new order beyond the start tile uses the march planner.
    pub(crate) fn new() -> Self {
        Self {
            column_turn: 36,
            approach_tiles: Some(0),
            ..Self::default()
        }
    }
}

#[derive(Debug)]
struct Inactive {
    group: Box<Group>,
    watch: Option<Watch>,
    doze: Option<Doze>,
}

/// A group dozing until its next turn (`GameWorld::doze_group`): the tick it
/// began, and whether its members bank their slot walk for the ticks it
/// sleeps (a sitting-out group does; a rider is placed, a waiter stands).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Doze {
    pub(crate) owner: PlayerId,
    pub(crate) since: u64,
    pub(crate) bank: bool,
    /// The anchor sleeps with the group. A wake restores the carrier.
    pub(crate) anchor: bool,
    pub(crate) escort: bool,
}

/// Where a group taken by `Formations::take` stood.
pub(crate) struct Place(Option<(Option<Watch>, Option<Doze>)>);

#[derive(Debug)]
pub(in crate::game_world::formation::steering) struct Watch {
    pub(in crate::game_world::formation::steering) owner: PlayerId,
    chunks: Coverage,
}

#[derive(Debug)]
enum Coverage {
    Area(TileRect),
    Sparse(BTreeSet<ChunkCoord>),
}

impl Watch {
    pub(in crate::game_world::formation::steering) fn area(
        owner: PlayerId,
        area: TileRect,
    ) -> Self {
        Self {
            owner,
            chunks: Coverage::Area(area),
        }
    }

    pub(in crate::game_world::formation::steering) fn sparse(
        owner: PlayerId,
        chunks: BTreeSet<ChunkCoord>,
    ) -> Self {
        Self {
            owner,
            chunks: Coverage::Sparse(chunks),
        }
    }

    // A rider's area is a rectangle. Keep its exact bounds even if the
    // group's footprint changes before it wakes. Parked files instead
    // subscribe to a sparse union of disjoint member neighbourhoods.
    fn visit(&self, visit: impl FnMut(ChunkCoord)) {
        match &self.chunks {
            Coverage::Area(area) => look_chunks(*area, SPATIAL_CHUNK_TILES).for_each(visit),
            Coverage::Sparse(keys) => keys.iter().copied().for_each(visit),
        }
    }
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
            .map(|g| &**g)
    }

    pub(crate) fn get_mut(&mut self, id: &EntityId) -> Option<&mut Group> {
        self.active
            .get_mut(id)
            .or_else(|| self.inactive.get_mut(id).map(|g| &mut g.group))
            .map(|g| &mut **g)
    }

    /// Waiting carriers still owe a route, and dozing groups their march.
    /// Parked final slots are placement work after the navigation order has
    /// completed.
    pub(in crate::game_world::formation) fn with_movement_goal(
        &self,
        id: EntityId,
    ) -> Option<&Group> {
        self.active.get(&id).map(|g| &**g).or_else(|| {
            self.inactive
                .get(&id)
                .filter(|formation| self.waiting.contains(id) || formation.doze.is_some())
                .map(|formation| &*formation.group)
        })
    }

    pub(crate) fn contains_key(&self, id: &EntityId) -> bool {
        self.get(id).is_some()
    }

    pub(crate) fn insert(&mut self, id: EntityId, group: impl Into<Box<Group>>) {
        let group = group.into();
        debug_assert!(!self.contains_key(&id));
        if group.settled {
            self.inactive.insert(
                id,
                Inactive {
                    group,
                    watch: None,
                    doze: None,
                },
            );
        } else {
            self.active.insert(id, group);
        }
    }

    pub(crate) fn remove(&mut self, id: &EntityId) -> Option<Box<Group>> {
        if let Some(group) = self.active.remove(id) {
            return Some(group);
        }
        let inactive = self.inactive.remove(id)?;
        Some(self.unsubscribe(id, inactive))
    }

    fn unsubscribe(&mut self, id: &EntityId, inactive: Inactive) -> Box<Group> {
        let Inactive { group, watch, doze } = inactive;
        if doze.is_some_and(|d| d.escort) {
            for member in &group.members {
                self.escorted.remove(member.id);
            }
        }
        self.dozing -= usize::from(doze.is_some());
        self.sleeping_carriers -=
            usize::from(doze.is_some_and(|d| d.anchor || group.column_since.is_some()));
        if let Some(watch) = watch {
            self.watching -= 1;
            self.waiting.remove(*id);
            watch.visit(|chunk| {
                if let std::collections::hash_map::Entry::Occupied(mut bucket) =
                    self.by_chunk.entry(chunk)
                {
                    bucket.get_mut().remove(&(watch.owner, *id));
                    if bucket.get().is_empty() {
                        bucket.remove();
                    }
                }
            });
        }
        group
    }

    /// Those of the sorted `asked` order ids some group still marches under.
    pub(in crate::game_world::formation) fn marching_orders(&self, asked: &[u32]) -> BTreeSet<u32> {
        let named = |group: &Group| {
            let order = group.marker.order_id;
            asked.binary_search(&order).is_ok().then_some(order)
        };
        let mut found = self.inactive.par_filter_map(|_, g| named(&g.group));
        found.extend(self.active.par_filter_map(|_, g| named(g)));
        found.into_iter().collect()
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&EntityId, &Group)> {
        let mut active = self.active.iter().map(|(id, g)| (id, &**g)).peekable();
        let mut inactive = self
            .inactive
            .iter()
            .map(|(id, g)| (id, &*g.group))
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

    /// Takes a group out for a moment; `put` sets it back where it stood,
    /// parked or dozing with the same watch, or active. Its chunk entries
    /// stay: a carrier marching a dozing group's anchor does not wake it.
    pub(crate) fn take(&mut self, id: &EntityId) -> Option<(Box<Group>, Place)> {
        if let Some(group) = self.active.remove(id) {
            return Some((group, Place(None)));
        }
        let Inactive { group, watch, doze } = self.inactive.remove(id)?;
        Some((group, Place(Some((watch, doze)))))
    }

    pub(crate) fn put(&mut self, id: EntityId, group: Box<Group>, place: Place) {
        match place.0 {
            None => self.insert(id, group),
            Some((watch, doze)) => {
                self.inactive.insert(id, Inactive { group, watch, doze });
            }
        }
    }

    pub(super) fn park(&mut self, id: EntityId, watch: Watch, waiting: bool) {
        if self.subscribe(id, Some(watch), None) && waiting {
            self.waiting.insert(id);
        }
        self.parked_total += 1;
    }

    /// Parks an active group until its next turn (`doze`), not counted as
    /// parked: the `formations_parked` row counts groups parked for good.
    /// Without a watch only its id wakes it early (an order, a fight).
    pub(in crate::game_world::formation::steering) fn doze(
        &mut self,
        id: EntityId,
        watch: Option<Watch>,
        doze: Doze,
    ) {
        if self.subscribe(id, watch, Some(doze)) {
            if doze.escort {
                for member in &self.inactive[&id].group.members {
                    self.escorted.insert(member.id);
                }
            }
            self.dozing += 1;
            self.sleeping_carriers +=
                usize::from(doze.anchor || self.inactive[&id].group.column_since.is_some());
        }
    }

    /// The doze of the group `id`, if it dozes.
    pub(in crate::game_world::formation) fn dozing(&self, id: &EntityId) -> Option<Doze> {
        self.inactive.get(id).and_then(|g| g.doze)
    }

    /// Whether the group `id` dozes as a rider: a doze with a watch.
    pub(in crate::game_world::formation) fn dozing_ride(&self, id: &EntityId) -> bool {
        self.inactive
            .get(id)
            .is_some_and(|g| g.doze.is_some() && g.watch.is_some())
    }

    fn subscribe(&mut self, id: EntityId, watch: Option<Watch>, doze: Option<Doze>) -> bool {
        let Some(group) = self.active.remove(&id) else {
            return false;
        };
        if let Some(watch) = &watch {
            self.watching += 1;
            watch.visit(|chunk| {
                self.by_chunk
                    .entry(chunk)
                    .or_default()
                    .insert((watch.owner, id));
            });
        }
        self.inactive.insert(id, Inactive { group, watch, doze });
        true
    }

    pub(in crate::game_world::formation) fn is_parked(&self, id: &EntityId) -> bool {
        self.inactive
            .get(id)
            .is_some_and(|g| g.watch.is_some() || g.doze.is_some())
    }

    /// Inspect the wake before removing its subscriptions. Settled groups
    /// have no wake and stay inactive.
    pub(super) fn wake(&mut self, id: EntityId) -> Option<(bool, Option<Doze>)> {
        let inactive = self.inactive.get(&id)?;
        let doze = inactive.doze;
        if doze.is_none() && inactive.watch.is_none() {
            return None;
        }
        let waiting = self.waiting.contains(id)
            || doze.is_some_and(|d| d.anchor)
            || inactive.group.column_since.is_some();
        let inactive = self.inactive.remove(&id)?;
        let group = self.unsubscribe(&id, inactive);
        if waiting {
            self.woken_waiters.push(id);
        }
        self.active.insert(id, group);
        Some((waiting, doze))
    }

    pub(super) fn watched_in(
        &self,
        chunk: ChunkCoord,
    ) -> impl Iterator<Item = (PlayerId, EntityId)> + '_ {
        self.by_chunk.get(&chunk).into_iter().flatten().copied()
    }

    pub(super) fn parked(&self) -> impl Iterator<Item = (PlayerId, EntityId)> + '_ {
        self.inactive.iter().filter_map(|(&id, g)| {
            let owner = g.watch.as_ref().map(|w| w.owner);
            Some((owner.or(g.doze.map(|d| d.owner))?, id))
        })
    }

    pub(crate) fn has_parked(&self) -> bool {
        self.watching > 0 || self.dozing > 0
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

impl Formations {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{deque, hash, set, vector};
        let groups = self.iter().map(|(_, group)| {
            size_of::<Group>()
                + vector(&group.members)
                + deque(&group.queue)
                + vector(&group.path.points)
                + vector(&group.path.lengths)
        });
        let watches =
            self.inactive
                .values()
                .filter_map(|record| match &record.watch.as_ref()?.chunks {
                    Coverage::Sparse(chunks) => Some(set(chunks)),
                    Coverage::Area(_) => None,
                });
        self.active.storage_bytes()
            + self.inactive.storage_bytes()
            + groups.sum::<usize>()
            + watches.sum::<usize>()
            + hash(&self.by_chunk)
            + self.by_chunk.values().map(set).sum::<usize>()
            + self.waiting.storage_bytes()
            + vector(&self.on_turn)
            + vector(&self.woken_waiters)
    }
}
