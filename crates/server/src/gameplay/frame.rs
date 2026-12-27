//! Retained shared unit states and owner lists. After the initial build only
//! the simulation's changed ids are read; idle units and lists stay in place.
use super::sight::Sight;
use aoe_core::{EntityId, PlayerId, Tick, TileRect};
use aoe_protocol::{GameplayUnitState, MAX_SUBSCRIBED_UNITS};
use aoe_simulation::GameWorld;
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

const ABSENT: u32 = u32::MAX;
const PART: usize = 1 << 12;
/// Changed units one pool task converts at least.
const CONVERT_TASK: usize = 256;

#[derive(Default)]
struct Owned {
    selected: BTreeMap<usize, u64>,
    overflow: BTreeMap<usize, u64>,
    keys: BTreeSet<u64>,
}
impl Owned {
    fn insert(&mut self, rank: usize, key: u64) {
        if self.selected.len() > MAX_SUBSCRIBED_UNITS
            && let Some((&last, _)) = self.selected.last_key_value()
        {
            if rank > last {
                self.overflow.insert(rank, key);
                return;
            }
            if let Some((rank, key)) = self.selected.pop_last() {
                self.keys.remove(&key);
                self.overflow.insert(rank, key);
            }
        }
        self.selected.insert(rank, key);
        self.keys.insert(key);
    }
    fn remove(&mut self, rank: usize) {
        if let Some(key) = self.selected.remove(&rank) {
            self.keys.remove(&key);
            if let Some((rank, key)) = self.overflow.pop_first() {
                self.selected.insert(rank, key);
                self.keys.insert(key);
            }
        } else {
            self.overflow.remove(&rank);
        }
    }
}

/// Slots changed this tick: a bit per slot for constant-time lookups from
/// every session's diff, and the list of set slots to clear next tick.
#[derive(Default)]
struct Marks {
    bits: Vec<u64>,
    set: Vec<u32>,
}
impl Marks {
    fn all(count: usize) -> Self {
        let mut marks = Self::default();
        for slot in 0..count as u32 {
            marks.insert(slot);
        }
        marks
    }
    fn insert(&mut self, slot: u32) {
        let (word, bit) = (slot as usize / 64, 1u64 << (slot % 64));
        if word >= self.bits.len() {
            self.bits.resize(word + 1, 0);
        }
        if self.bits[word] & bit == 0 {
            self.bits[word] |= bit;
            self.set.push(slot);
        }
    }
    fn contains(&self, slot: u32) -> bool {
        self.bits
            .get(slot as usize / 64)
            .is_some_and(|word| word & (1u64 << (slot % 64)) != 0)
    }
    fn clear(&mut self) {
        for slot in self.set.drain(..) {
            self.bits[slot as usize / 64] = 0;
        }
    }
}

/// Entity ids are allocated sequentially and already bound the simulation's
/// UnitIndex. Frame slots remain stable when storage ranks change.
struct Slots(Vec<u32>);

impl Slots {
    fn get(&self, id: &EntityId) -> Option<&u32> {
        self.0.get(id.0 as usize).filter(|&&slot| slot != ABSENT)
    }

    fn insert(&mut self, id: EntityId, slot: u32) {
        let at = id.0 as usize;
        if at >= self.0.len() {
            self.0.resize(at + 1, ABSENT);
        }
        self.0[at] = slot;
    }

    fn remove(&mut self, id: &EntityId) {
        self.0[id.0 as usize] = ABSENT;
    }
}

pub(super) struct UnitFrame {
    parts: Vec<Vec<GameplayUnitState>>,
    owner: Vec<u16>,
    /// Whether the slot's unit is in its owner's lists.
    listed: Vec<bool>,
    rank: Vec<usize>,
    index: Slots,
    own: BTreeMap<PlayerId, Owned>,
    free: Vec<u32>,
    tick: Tick,
    generation: u64,
    base: Option<u64>,
    changed: Marks,
    /// The frame before `base`, and the slots changed on the tick between:
    /// an AI session viewed every second tick diffs against that frame.
    earlier: Option<u64>,
    before: Marks,
    visited: usize,
    converted: usize,
}

pub(super) struct Lens {
    pub viewer: PlayerId,
    /// Fog hides nothing from this session.
    pub everything: bool,
    pub primary: EntityId,
    pub region: TileRect,
    pub watch_towns: bool,
}
#[derive(Default)]
pub(super) struct Scratch {
    ids: Vec<EntityId>,
    keys: Vec<u64>,
}
fn key(id: EntityId, slot: u32) -> u64 {
    u64::from(id.0) << 32 | u64::from(slot)
}

impl UnitFrame {
    /// Ownership transfers between ticks so retaining an idle frame does not
    /// copy its states or indexes. A missed tick rebuilds from authoritative
    /// state; the single-tick journal cannot cover a gap.
    pub(super) fn build(
        world: &GameWorld,
        threads: usize,
        generation: u64,
        previous: Option<Self>,
    ) -> Option<Self> {
        let Some(mut frame) = previous.filter(|p| p.tick.0 + 1 == world.tick().0) else {
            return Self::initial(world, threads, generation);
        };
        frame.earlier = frame.base;
        frame.base = Some(frame.generation);
        frame.generation = generation;
        frame.tick = world.tick();
        std::mem::swap(&mut frame.before, &mut frame.changed);
        frame.changed.clear();
        frame.visited = world.unit_changes().len();
        frame.converted = 0;
        // Converting a changed unit only reads the world, so the states are
        // built on the pool; the lists below are updated in change order.
        let convert = |id: &EntityId| {
            world.unit(*id).map(|unit| {
                let state = super::economy::unit_state(world, &unit);
                let rank = world.unit_storage_slot(*id);
                (state, rank, world.unit_visible_to(unit.player, *id))
            })
        };
        let changes = world.unit_changes();
        let converted = if threads <= 1 || changes.len() < 2 * CONVERT_TASK {
            changes.iter().map(convert).collect::<Vec<_>>()
        } else {
            aoe_simulation::workers::collect(
                changes.par_iter().with_min_len(CONVERT_TASK).map(convert),
                CONVERT_TASK,
            )
        };
        // A unit listed under the same owner at the same rank, and still
        // visible, keeps its list entry: removing and reinserting it would
        // leave the lists as they are.
        let kept = changes
            .iter()
            .zip(&converted)
            .map(|(id, converted)| {
                let (Some(&slot), Some((state, Some(rank), true))) =
                    (frame.index.get(id), converted)
                else {
                    return false;
                };
                let slot = slot as usize;
                frame.listed[slot]
                    && frame.owner[slot] == state.player.0
                    && frame.rank[slot] == *rank
            })
            .collect::<Vec<_>>();
        // Remove old list entries first: swap-removal may assign their ranks
        // to another changed id in this same batch.
        for ((id, kept), state) in changes.iter().zip(&kept).zip(&converted) {
            if let Some(&slot) = frame.index.get(id) {
                if !kept {
                    let owner = PlayerId(frame.owner[slot as usize]);
                    if let Some(own) = frame.own.get_mut(&owner) {
                        own.remove(frame.rank[slot as usize]);
                    }
                    frame.listed[slot as usize] = false;
                }
                if state.is_none() {
                    frame.index.remove(id);
                    frame.free.push(slot);
                }
            }
        }
        for ((id, converted), kept) in changes.iter().zip(converted).zip(kept) {
            let Some((state, rank, visible)) = converted else {
                continue;
            };
            frame.converted += 1;
            let slot = if let Some(&slot) = frame.index.get(id) {
                if *frame.state(slot) != state {
                    frame.changed.insert(slot);
                }
                frame.parts[slot as usize / PART][slot as usize % PART] = state;
                slot
            } else {
                let slot = frame.insert(state);
                frame.changed.insert(slot);
                slot
            };
            let rank = rank?;
            frame.owner[slot as usize] = state.player.0;
            frame.rank[slot as usize] = rank;
            if visible && !kept {
                frame
                    .own
                    .entry(state.player)
                    .or_default()
                    .insert(rank, key(*id, slot));
                frame.listed[slot as usize] = true;
            }
        }
        Some(frame)
    }

    fn initial(world: &GameWorld, threads: usize, generation: u64) -> Option<Self> {
        let count = world.units().len();
        let wanted = count.div_ceil(PART);
        let part = |at: usize| {
            world
                .units_range(at * PART..((at + 1) * PART).min(count))
                .map(|u| super::economy::unit_state(world, &u))
                .collect::<Vec<_>>()
        };
        let parts = if threads <= 1 || wanted <= 1 {
            (0..wanted).map(part).collect()
        } else {
            let grain = wanted.div_ceil(threads);
            aoe_simulation::workers::collect(
                (0..wanted).into_par_iter().with_min_len(grain).map(|at| {
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| part(at))).ok()
                }),
                grain,
            )
            .into_iter()
            .collect::<Option<Vec<_>>>()?
        };
        let mut frame = Self {
            parts,
            owner: Vec::with_capacity(count),
            listed: vec![false; count],
            rank: (0..count).collect(),
            index: Slots(vec![ABSENT; count]),
            own: BTreeMap::new(),
            free: Vec::new(),
            tick: world.tick(),
            generation,
            base: None,
            changed: Marks::all(count),
            earlier: None,
            before: Marks::default(),
            visited: count,
            converted: count,
        };
        for (slot, state) in frame.parts.iter().flatten().enumerate() {
            frame.index.insert(state.id, slot as u32);
            frame.owner.push(state.player.0);
            if world.unit_visible_to(state.player, state.id) {
                frame.listed[slot] = true;
                frame
                    .own
                    .entry(state.player)
                    .or_default()
                    .insert(slot, key(state.id, slot as u32));
            }
        }
        Some(frame)
    }

    fn insert(&mut self, state: GameplayUnitState) -> u32 {
        let slot = if let Some(slot) = self.free.pop() {
            self.parts[slot as usize / PART][slot as usize % PART] = state;
            slot
        } else {
            let slot = self.owner.len() as u32;
            if (slot as usize).is_multiple_of(PART) {
                self.parts.push(Vec::new());
            }
            self.parts[slot as usize / PART].push(state);
            self.owner.push(state.player.0);
            self.listed.push(false);
            self.rank.push(0);
            slot
        };
        self.index.insert(state.id, slot);
        slot
    }

    pub(super) fn visited(&self) -> usize {
        self.visited
    }
    pub(super) fn work(&self) -> (usize, usize) {
        (self.converted, self.changed.set.len())
    }
    /// Whether AI sessions are viewed on this frame's tick.
    pub(super) fn ai_due(&self) -> bool {
        self.tick.0.is_multiple_of(super::tick::AI_VIEW_TICKS)
    }

    pub(super) fn tick(&self) -> Tick {
        self.tick
    }

    pub(super) fn generation(&self) -> u64 {
        self.generation
    }
    pub(super) fn unchanged_since(&self, held: Option<u64>, slot: u32) -> bool {
        held.is_some()
            && !self.changed.contains(slot)
            && (held == self.base || (held == self.earlier && !self.before.contains(slot)))
    }
    pub(super) fn state(&self, slot: u32) -> &GameplayUnitState {
        &self.parts[slot as usize / PART][slot as usize % PART]
    }

    /// The units a session sees this tick, as slots sorted by id: whatever
    /// stands in its region and is visible to its viewer, plus owned units
    /// and the visible contacts around a Rust AI's towns.
    pub(super) fn current(
        &self,
        world: &GameWorld,
        lens: &Lens,
        scratch: &mut Scratch,
    ) -> Vec<u32> {
        let sight = Sight::of(world, lens.viewer, lens.everything);
        let visible = |state: &GameplayUnitState| sight.unit(world, state.player, state.id);
        let economy = world.player_economy(lens.viewer).is_some();
        let own = self
            .own
            .get(&lens.viewer)
            .filter(|_| economy)
            .map(|own| &own.keys);
        let own_len = own.map_or(0, BTreeSet::len);
        // A complete list already holds every unit the viewer owns.
        let remaining = MAX_SUBSCRIBED_UNITS
            .checked_sub(own_len)
            .filter(|_| economy);
        let own_complete = remaining.is_some();
        let Scratch { ids, keys } = scratch;
        ids.clear();
        keys.clear();
        world.collect_chunk_unit_ids(lens.region, ids);
        for id in ids.iter() {
            let slot = self.index.get(id).copied().unwrap_or(ABSENT);
            if slot == ABSENT || (own_complete && self.owner[slot as usize] == lens.viewer.0) {
                continue;
            }
            let state = self.state(slot);
            if lens.region.contains(state.position.tile_floor()) && visible(state) {
                keys.push(key(state.id, slot));
            }
        }
        if !economy {
            let slot = self.index.get(&lens.primary).copied().unwrap_or(ABSENT);
            if slot != ABSENT && visible(self.state(slot)) {
                keys.push(key(lens.primary, slot));
            }
        }
        keys.sort_unstable();
        // The primary unit may already be in the region scan.
        keys.dedup();
        if lens.watch_towns
            && let Some(remaining) = remaining
        {
            let limit = remaining.saturating_sub(keys.len());
            let contacts =
                super::fanout::defence::contacts(world, lens.viewer, lens.region, ids, limit);
            if !contacts.is_empty() {
                keys.extend(
                    contacts.into_iter().filter_map(|unit| {
                        self.index.get(&unit.id).map(|&slot| key(unit.id, slot))
                    }),
                );
                keys.sort_unstable();
            }
        }
        let mut slots = Vec::with_capacity(keys.len() + own_len);
        let (mut a, mut b) = (keys.iter().peekable(), own.into_iter().flatten().peekable());
        loop {
            let next = match (a.peek(), b.peek()) {
                (Some(x), Some(y)) if x <= y => {
                    if x == y {
                        b.next();
                    }
                    a.next()
                }
                (Some(_), Some(_)) | (None, Some(_)) => b.next(),
                (Some(_), None) => a.next(),
                (None, None) => break,
            };
            if let Some(key) = next {
                slots.push(*key as u32);
            }
        }
        slots
    }
}

#[path = "frame/tests.rs"]
#[cfg(test)]
mod tests;

impl UnitFrame {
    pub(super) fn storage_bytes(&self) -> usize {
        use super::probe::memory::{tree, vector};
        let marks = |marks: &Marks| vector(&marks.bits) + vector(&marks.set);
        let mut bytes = size_of::<Self>()
            + vector(&self.parts)
            + self.parts.iter().map(vector).sum::<usize>()
            + vector(&self.index.0)
            + vector(&self.owner)
            + vector(&self.listed)
            + vector(&self.rank)
            + vector(&self.free)
            + marks(&self.changed)
            + marks(&self.before)
            + tree(&self.own);
        for owner in self.own.values() {
            bytes +=
                tree(&owner.selected) + tree(&owner.overflow) + owner.keys.len() * size_of::<u64>();
        }
        bytes
    }
}
