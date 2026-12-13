//! Idle occupancy and deterministic bounded separation work.
use super::cells::{Cell, OFFSETS, adjacent, key};
use aoe_core::{EntityId, TileCoord};
use std::collections::{BTreeSet, HashMap};
use std::ops::Bound::{Excluded, Unbounded};
const IDLE_VISITS_PER_TICK: usize = 32;
/// Bodies one visit inspects in a cell: far above a settled crowd (about six
/// per tile).
/// Record threshold: cell
const NEAR_WINDOW: usize = 96;
/// Pushes a unit takes before neighbours stop waking it.
/// Record threshold: unit
const PUSH_BUDGET: u16 = 64;
/// One unit's settling record: pushes taken, and failed visits (a hemmed-in
/// unit retries a few times, then sleeps until a neighbour changes).
#[derive(Clone, Copy, Debug, Default)]
struct Settle {
    pushes: u16,
    stalls: u8,
}
#[derive(Debug, Default)]
pub(crate) struct IdleSpacing {
    cells: HashMap<u64, Cell>,
    slots: Vec<usize>,
    candidates: [BTreeSet<EntityId>; 4],
    cursor: [Option<EntityId>; 4],
    /// Idle units that may overlap a neighbour: set when a unit arrives, is
    /// born or is pushed beside them. A visit drains the set, so a settled
    /// crowd costs nothing and a stacked one costs work proportional to its
    /// overlaps, with no per-tick cap. Derived from positions, so it is not
    /// hashed: a restored world wakes every idle unit once.
    dirty: [BTreeSet<EntityId>; 4],
    /// Per unit, since its last arrival nearby (see `wake_pushed`).
    settle: Vec<Settle>,
    #[cfg(test)]
    pub(crate) inspected_units: usize,
    #[cfg(test)]
    pub(crate) adjacent_visits: usize,
}
impl IdleSpacing {
    /// An arrival, birth or release: the unit and its budget start afresh.
    pub(crate) fn wake(&mut self, id: EntityId) {
        self.dirty[id.0 as usize % 4].insert(id);
        if let Some(settle) = self.settle.get_mut(id.0 as usize) {
            *settle = Settle::default();
        }
    }

    /// A neighbour was pushed: look again, until this unit has spent its
    /// settling budget. Only a new arrival nearby renews the budget, so a
    /// pack that jostles without converging goes quiet instead of cycling.
    pub(crate) fn wake_pushed(&mut self, id: EntityId) {
        let at = id.0 as usize;
        if at >= self.settle.len() {
            self.settle.resize(at + 1, Settle::default());
        }
        if self.settle[at].pushes >= PUSH_BUDGET {
            return;
        }
        self.dirty[at % 4].insert(id);
    }

    pub(crate) fn note_push(&mut self, id: EntityId) {
        let at = id.0 as usize;
        if at >= self.settle.len() {
            self.settle.resize(at + 1, Settle::default());
        }
        self.settle[at].pushes = self.settle[at].pushes.saturating_add(1);
    }

    /// Wake every idle unit in the tile and its occupied neighbours.
    pub(crate) fn wake_around(&mut self, tile: TileCoord, arrival: bool) {
        let Some(cell) = self.cells.get(&key(tile)) else {
            return;
        };
        let mut occupied = cell.adjacent;
        if cell.units.len() < 2 && occupied == 0 {
            return;
        }
        // A cell over the window is a stack: its members keep themselves
        // awake while their scans are incomplete, so waking each of them for
        // every neighbour that moves would be quadratic.
        let mut woken = Vec::new();
        if cell.units.len() <= NEAR_WINDOW {
            woken.extend_from_slice(&cell.units);
        }
        while occupied != 0 {
            let direction = occupied.trailing_zeros() as usize;
            occupied &= occupied - 1;
            let (x, y) = OFFSETS[direction];
            if let Some(cell) = self.cells.get(&key(TileCoord::new(tile.x + x, tile.y + y)))
                && cell.units.len() <= NEAR_WINDOW
            {
                woken.extend_from_slice(&cell.units);
            }
        }
        for id in woken {
            if arrival {
                self.wake(id);
            } else {
                self.wake_pushed(id);
            }
        }
    }

    /// Revisit a unit that saw only part of a stack, within its settling budget.
    pub(crate) fn keep_awake(&mut self, id: EntityId) {
        self.note_push(id);
        self.wake_pushed(id);
    }

    /// True after two failed visits: the pack around the unit is jammed.
    pub(crate) fn stalled(&self, id: EntityId) -> bool {
        self.settle
            .get(id.0 as usize)
            .is_some_and(|s| s.stalls >= 2)
    }

    /// A visit that overlapped but could not step: look again, a few times.
    pub(crate) fn retry(&mut self, id: EntityId) {
        let at = id.0 as usize;
        if at >= self.settle.len() {
            self.settle.resize(at + 1, Settle::default());
        }
        if self.settle[at].stalls < 8 {
            self.settle[at].stalls += 1;
            self.dirty[at % 4].insert(id);
        }
    }

    /// Idle units in the tile and its eight neighbours. A cell of at most
    /// `NEAR_WINDOW` bodies (a settled army never exceeds it) is returned
    /// whole. A stack beyond it returns a window that rotates with `salt`,
    /// flagged incomplete: the caller stays awake until a whole look.
    pub(crate) fn nearby(&self, tile: TileCoord, salt: u64) -> (Vec<EntityId>, bool) {
        let mut found = Vec::new();
        let mut complete = true;
        for other in std::iter::once(tile).chain(adjacent(tile)) {
            let Some(cell) = self.cells.get(&key(other)) else {
                continue;
            };
            if cell.units.len() <= NEAR_WINDOW {
                found.extend_from_slice(&cell.units);
                continue;
            }
            complete = false;
            let start = (salt % cell.units.len() as u64) as usize;
            for n in 0..NEAR_WINDOW {
                found.push(cell.units[(start + n) % cell.units.len()]);
            }
        }
        (found, complete)
    }

    pub(crate) fn take_candidates(&mut self, phase: usize) -> Vec<EntityId> {
        let mut batch: Vec<_> = std::mem::take(&mut self.dirty[phase]).into_iter().collect();
        let candidates = &self.candidates[phase];
        if candidates.len() <= IDLE_VISITS_PER_TICK {
            self.cursor[phase] = None;
            batch.extend(candidates.iter().copied());
            return batch;
        }
        let start = self.cursor[phase].map_or(Unbounded, Excluded);
        let scanned: Vec<_> = candidates
            .range((start, Unbounded))
            .chain(candidates.iter())
            .take(IDLE_VISITS_PER_TICK)
            .copied()
            .collect();
        self.cursor[phase] = scanned.last().copied();
        batch.extend(scanned);
        batch
    }
    pub(crate) fn update_hash(&self, hash: &mut blake3::Hasher) {
        for cursor in self.cursor {
            hash.update(&cursor.map_or(u64::MAX, |id| u64::from(id.0)).to_le_bytes());
        }
    }
    pub(crate) fn insert(&mut self, id: EntityId, tile: TileCoord) {
        self.enter(id, tile, true);
    }
    /// Join the index; a step of a unit already there is not an arrival.
    fn enter(&mut self, id: EntityId, tile: TileCoord, arrival: bool) {
        if self.contains(id) {
            return;
        }
        self.place(id, tile);
        if self
            .cells
            .get(&key(tile))
            .is_some_and(|c| c.units.len() > 1 || c.adjacent != 0)
        {
            if arrival {
                self.wake(id);
            } else {
                self.wake_pushed(id);
            }
        }
        self.wake_around(tile, arrival);
    }
    fn place(&mut self, id: EntityId, tile: TileCoord) {
        let at = id.0 as usize;
        if self.slots.get(at).is_some_and(|&slot| slot != usize::MAX) {
            return;
        }
        if at >= self.slots.len() {
            self.slots.resize(at + 1, usize::MAX);
        }
        let cell = self.cells.entry(key(tile)).or_default();
        self.slots[at] = cell.units.len();
        cell.units.push(id);
        match cell.units.len() {
            1 => {}
            2 if cell.adjacent == 0 => {
                for &id in &cell.units {
                    self.candidates[id.0 as usize % 4].insert(id);
                }
                return;
            }
            _ => {
                self.candidates[id.0 as usize % 4].insert(id);
                return;
            }
        }
        let mut occupied = 0_u8;
        for (direction, other) in adjacent(tile).enumerate() {
            #[cfg(test)]
            {
                self.adjacent_visits += 1;
            }
            let Some(cell) = self.cells.get_mut(&key(other)) else {
                continue;
            };
            occupied |= 1 << direction;
            if cell.adjacent == 0 && cell.units.len() == 1 {
                let other = cell.units[0];
                self.candidates[other.0 as usize % 4].insert(other);
            }
            cell.adjacent |= 1 << (7 - direction);
        }
        self.cells
            .get_mut(&key(tile))
            .expect("inserted tile")
            .adjacent = occupied;
        if occupied > 0 {
            self.candidates[id.0 as usize % 4].insert(id);
        }
    }
    pub(crate) fn remove(&mut self, id: EntityId, tile: TileCoord) {
        let Some(&slot) = self
            .slots
            .get(id.0 as usize)
            .filter(|&&slot| slot != usize::MAX)
        else {
            return;
        };
        let Some(cell) = self.cells.get_mut(&key(tile)) else {
            return;
        };
        if cell.units.get(slot) != Some(&id) {
            return;
        }
        cell.units.swap_remove(slot);
        self.slots[id.0 as usize] = usize::MAX;
        if let Some(displaced) = cell.units.get(slot) {
            self.slots[displaced.0 as usize] = slot;
        }
        self.candidates[id.0 as usize % 4].remove(&id);
        self.dirty[id.0 as usize % 4].remove(&id);
        match cell.units.len() {
            0 => {
                let mut occupied = cell.adjacent;
                self.cells.remove(&key(tile));
                while occupied != 0 {
                    let direction = occupied.trailing_zeros() as usize;
                    occupied &= occupied - 1;
                    let (x, y) = OFFSETS[direction];
                    #[cfg(test)]
                    {
                        self.adjacent_visits += 1;
                    }
                    let Some(cell) = self
                        .cells
                        .get_mut(&key(TileCoord::new(tile.x + x, tile.y + y)))
                    else {
                        continue;
                    };
                    cell.adjacent &= !(1 << (7 - direction));
                    if cell.adjacent == 0 && cell.units.len() == 1 {
                        let other = cell.units[0];
                        self.candidates[other.0 as usize % 4].remove(&other);
                    }
                }
            }
            1 if cell.adjacent == 0 => {
                let other = cell.units[0];
                self.candidates[other.0 as usize % 4].remove(&other);
            }
            _ => {}
        }
    }
    pub(crate) fn contains(&self, id: EntityId) -> bool {
        self.slots
            .get(id.0 as usize)
            .is_some_and(|&slot| slot != usize::MAX)
    }

    #[inline(never)] // a symbol of its own for the Callgrind stage counters
    pub(crate) fn relocate(&mut self, id: EntityId, from: TileCoord, to: TileCoord) {
        if from == to {
            return;
        }
        // Reuse an isolated unit's empty 3x3 window. A one-tile step exposes
        // only three (axis) or five (diagonal) new tiles, without reallocating.
        if from.x.abs_diff(to.x) <= 1
            && from.y.abs_diff(to.y) <= 1
            && self
                .cells
                .get(&key(from))
                .is_some_and(|cell| cell.adjacent == 0 && cell.units.as_slice() == [id])
        {
            let mut cell = self.cells.remove(&key(from)).expect("isolated cell");
            for (direction, other) in adjacent(to).enumerate() {
                if other.x.abs_diff(from.x) <= 1 && other.y.abs_diff(from.y) <= 1 {
                    continue;
                }
                #[cfg(test)]
                {
                    self.adjacent_visits += 1;
                }
                let Some(neighbour) = self.cells.get_mut(&key(other)) else {
                    continue;
                };
                cell.adjacent |= 1 << direction;
                if neighbour.adjacent == 0 && neighbour.units.len() == 1 {
                    let other = neighbour.units[0];
                    self.candidates[other.0 as usize % 4].insert(other);
                }
                neighbour.adjacent |= 1 << (7 - direction);
            }
            if cell.adjacent != 0 {
                self.candidates[id.0 as usize % 4].insert(id);
            }
            let busy = cell.adjacent != 0;
            self.cells.insert(key(to), cell);
            if busy {
                self.wake_pushed(id);
            }
            self.wake_around(to, false);
            return;
        }
        self.remove(id, from);
        self.enter(id, to, false);
    }
}
