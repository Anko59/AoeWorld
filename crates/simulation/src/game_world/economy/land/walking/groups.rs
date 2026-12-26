//! Source membership and refresh phases for one branch of management.
use super::Walking;
use crate::{GameWorld, OfficeZone, OfficeZoneChunk};
use aoe_core::{EntityId, PlayerId, REFERENCE_HZ, TileCoord, TileRect};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

type Key = (u32, PlayerId);
type Shapes = BTreeMap<EntityId, Arc<[OfficeZoneChunk]>>;

/// Game seconds between two looks at one player's zones. Any felled tree on
/// the map makes every zone stale, so on the owner's Anatolia 4 (99 AIs) each
/// player rebuilt its Steward and Vassal zones every second: 66M of 640M
/// main-thread instructions a tick (#978). Ownership lagging a new wall or a
/// felled tree by a few seconds changes nothing a Steward does; a new or
/// removed office, or a bridge, is still seen within a second.
const REFRESH_SECONDS: u64 = 8;
/// A player no person watches looks every 32 seconds: what lags is the reach
/// of newly explored ground into a zone nobody sees (asia-10: every stale
/// look of a full replay was an exploration stamp, never a wall or a gate).
const UNWATCHED_REFRESH_SECONDS: u64 = 32;
/// After a restore no group has a zone yet. Each player's first look waits for
/// its own second of this many, so a loaded save builds one eighth of its
/// zones a second instead of all of them in the first.
pub(super) const FIRST_LOOK_SECONDS: u64 = 8;

#[derive(Debug, Default)]
pub(crate) struct Groups(BTreeMap<Key, Group>);

#[derive(Debug, Default)]
struct Group {
    sources: BTreeMap<EntityId, TileRect>,
    walking: Option<Arc<Walking>>,
    /// Only groups rendered by a browser allocate a shape cache.
    shapes: OnceLock<Box<Mutex<Shapes>>>,
    membership_changed: bool,
    /// A bridge changed the ground: looked at within a second, not a period;
    /// cleared by that look.
    ground_changed: bool,
}

impl Groups {
    /// One entry per player with a seat, in walking refresh order.
    pub(in super::super::super) fn players(&self) -> impl Iterator<Item = PlayerId> + '_ {
        self.0.keys().map(|&(_, player)| player)
    }

    /// Membership changes immediately at seating and removal, even
    /// while a group's walking field is still waiting for its refresh.
    pub(in super::super::super) fn holders(
        &self,
        player: PlayerId,
    ) -> impl Iterator<Item = EntityId> + '_ {
        self.0
            .get(&Self::key(player))
            .into_iter()
            .flat_map(|group| group.sources.keys().copied())
    }

    /// Every office of every group, in group and office order.
    pub(super) fn source_rects(&self) -> impl Iterator<Item = TileRect> + '_ {
        self.0
            .values()
            .flat_map(|group| group.sources.values().copied())
    }

    pub(super) fn clearing_count(&self) -> u64 {
        self.0
            .values()
            .filter_map(|group| group.walking.as_ref()?.clearings.as_ref())
            .map(|clearings| clearings.len() as u64)
            .sum()
    }

    /// Whether the player's offices changed: their published zones are then
    /// stale until the group's next look, within a second.
    pub(in super::super::super) fn set(
        &mut self,
        player: PlayerId,
        office: EntityId,
        source: Option<TileRect>,
    ) -> bool {
        let key = Self::key(player);
        let mut changed = false;
        if let Some(rect) = source {
            let group = self.0.entry(key).or_default();
            changed = group.sources.insert(office, rect) != Some(rect);
            group.membership_changed |= changed;
        } else if let Some(group) = self.0.get_mut(&key) {
            changed = group.sources.remove(&office).is_some();
            group.membership_changed |= changed;
            if group.sources.is_empty() {
                self.0.remove(&key);
            }
        }
        changed
    }

    pub(super) fn shapes(
        &self,
        viewer: PlayerId,
        fill_clearings: bool,
    ) -> impl Iterator<Item = OfficeZone> + '_ {
        let mut zones = Vec::new();
        if let Some(group) = self.0.get(&Self::key(viewer))
            && let Some(walking) = group.walking.as_deref()
        {
            let held = group.shapes.get_or_init(Default::default);
            let lock = || held.lock().unwrap_or_else(|error| error.into_inner());
            let missing: Vec<(EntityId, usize)> = {
                let shapes = lock();
                let new = group.sources.keys().filter(|&id| !shapes.contains_key(id));
                new.filter_map(|&id| Some((id, walking.index(id)?)))
                    .collect()
            };
            // Without the lock: a worker that waits here may pick up another
            // session of the same player.
            let built = crate::game_world::office::worker::map_due(&missing, |&(_, index)| {
                walking.build_shape(index, fill_clearings)
            });
            let mut shapes = lock();
            for ((id, _), shape) in missing.into_iter().zip(built) {
                shapes.insert(id, shape);
            }
            zones.extend(
                group
                    .sources
                    .keys()
                    .filter_map(|&id| Some((id, shapes.get(&id)?.clone()))),
            );
        }
        zones.into_iter()
    }

    pub(in super::super::super) fn owner(
        &self,
        player: PlayerId,
        tile: TileCoord,
    ) -> Option<EntityId> {
        self.0
            .get(&Self::key(player))?
            .walking
            .as_ref()?
            .owner(tile)
    }

    pub(super) fn key(player: PlayerId) -> Key {
        // Leave the economy's boundary tick to the existing defence pass.
        (1 + u32::from(player.0) % (REFERENCE_HZ - 1), player)
    }

    /// Every group looks again on its next turn of the second.
    pub(super) fn ground_changed(&mut self) {
        for group in self.0.values_mut() {
            group.ground_changed = true;
        }
    }

    /// The groups to look at this tick. A bridge's look is taken here, so a
    /// group it left current returns to its period.
    pub(in super::super::super) fn due(
        &mut self,
        tick: u64,
        tick_hz: u32,
        stagger_first: bool,
        watched: impl Fn(PlayerId) -> bool,
    ) -> Vec<Key> {
        let hz = u64::from(tick_hz);
        let phase = tick % hz;
        let bucket = |offset: u64| ((offset * u64::from(REFERENCE_HZ)).div_ceil(hz)) as u32;
        // A whole game second always services every reference bucket.
        // Tick one also covers the phase at world creation.
        let first = if tick == 1 { 0 } else { bucket(phase) };
        let second = tick / hz;
        self.0
            .range_mut((first, PlayerId(0))..(bucket(phase + 1), PlayerId(0)))
            .filter_map(|(&key, group)| {
                // Not its second yet: every flag stays set for the look.
                if stagger_first
                    && tick != 1
                    && group.walking.is_none()
                    && u64::from(key.1.0) % FIRST_LOOK_SECONDS != second % FIRST_LOOK_SECONDS
                {
                    return None;
                }
                let bridge = std::mem::take(&mut group.ground_changed);
                (tick == 1 || bridge || group.membership_changed || {
                    let period = if watched(key.1) {
                        REFRESH_SECONDS
                    } else {
                        UNWATCHED_REFRESH_SECONDS
                    };
                    u64::from(key.1.0) % period == second % period
                })
                .then_some(key)
            })
            .collect()
    }

    /// The groups of `watched` players that have no zone yet.
    pub(in super::super::super) fn unopened(&self, watched: impl Fn(PlayerId) -> bool) -> Vec<Key> {
        let groups = self.0.iter().filter(|(key, group)| {
            watched(key.1) && group.walking.is_none() && !group.sources.is_empty()
        });
        groups.map(|(&key, _)| key).collect()
    }

    /// Whether the player's zones have not been built yet.
    pub(in super::super::super) fn awaiting_first_look(&self, player: PlayerId) -> bool {
        self.0
            .get(&Self::key(player))
            .is_some_and(|group| group.walking.is_none())
    }

    pub(in super::super::super) fn refresh(
        &self,
        world: &GameWorld,
        key: Key,
        own_clearings: bool,
    ) -> Option<Arc<Walking>> {
        let group = self.0.get(&key)?;
        let old = group.walking.as_ref();
        if !group.membership_changed && old.is_some_and(|walking| walking.current(world, key.1)) {
            return None;
        }
        let sources = group
            .sources
            .iter()
            .map(|(&id, &rect)| (id, rect))
            .collect();
        Walking::new(world, key.1, sources, old, own_clearings).map(Arc::new)
    }

    pub(in super::super::super) fn publish(
        &mut self,
        key: Key,
        walking: Arc<Walking>,
        fill_clearings: bool,
    ) {
        if let Some(group) = self.0.get_mut(&key) {
            if let Some(shapes) = group.shapes.get_mut() {
                let shapes = shapes.get_mut().unwrap_or_else(|error| error.into_inner());
                // A rival can claim a clearing outside this Steward's walking
                // field. The raw owned raster can stay identical in that case.
                if fill_clearings
                    && (group.membership_changed
                        || (group.sources.len() > 1 && !walking.affected.is_empty()))
                {
                    shapes.clear();
                } else {
                    shapes.retain(|id, _| {
                        group.sources.contains_key(id) && !walking.zone_changed(*id)
                    });
                }
            }
            group.walking = Some(walking);
            group.membership_changed = false;
        }
    }
}

impl Groups {
    pub(super) fn storage_bytes(
        &self,
        geography: &mut super::patches::memory::Geography,
    ) -> (usize, usize) {
        use crate::game_world::changes::memory::{tree, vector};
        let mut grids = 0;
        let mut index = tree(&self.0);
        for group in self.0.values() {
            index += tree(&group.sources);
            if let Some(shapes) = group.shapes.get() {
                let shapes = shapes.lock().unwrap_or_else(|e| e.into_inner());
                index += tree(&shapes)
                    + shapes
                        .values()
                        .map(|shape| std::mem::size_of_val(&**shape))
                        .sum::<usize>();
            }
            let Some(walk) = group.walking.as_deref() else {
                continue;
            };
            index += vector(&walk.fields)
                + vector(&walk.sources)
                + tree(&walk.nearby)
                + walk.nearby.values().map(vector).sum::<usize>()
                + walk.patch_owners.storage_bytes(geography);
            for office in &walk.fields {
                geography.claims(&office.active.claims);
                grids += office.active.field.grid_bytes();
                index += std::mem::size_of_val(&*office.active.claims);
            }
            if let Some(clearings) = walk.clearings.as_deref() {
                index += tree(clearings);
            }
        }
        (grids, index)
    }
}
