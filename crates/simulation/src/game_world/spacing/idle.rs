//! Idle occupancy and deterministic bounded separation work.
use super::cells::{Cell, OFFSETS, adjacent, key};
use aoe_core::{EntityId, TileCoord};
use std::collections::{BTreeSet, HashMap};
/// Bodies one visit inspects in a cell: far above a settled crowd (about six
/// per tile).
/// Record threshold: cell
const NEAR_WINDOW: usize = 96;
#[derive(Debug, Default)]
pub(crate) struct IdleSpacing {
    cells: HashMap<u64, Cell>,
    slots: Vec<usize>,
    /// Idle units that may overlap a neighbour: set when a unit arrives, is
    /// born or is pushed beside them. A visit drains the set, so a settled
    /// crowd costs nothing and a stacked one costs work proportional to its
    /// overlaps, with no per-tick cap. It is a function of the positions, so it is not
    /// hashed or saved: a restore wakes every unit once, and a unit that is asleep
    /// never has a lower-numbered idle body inside its radius that it can leave.
    dirty: [BTreeSet<EntityId>; 4],
    #[cfg(test)]
    pub(crate) inspected_units: usize,
    #[cfg(test)]
    pub(crate) adjacent_visits: usize,
    #[cfg(test)]
    pub(crate) woken_visits: usize,
}
impl IdleSpacing {
    /// Wake every idle unit in the tile and its occupied neighbours.
    pub(crate) fn wake(&mut self, id: EntityId) {
        self.dirty[id.0 as usize % 4].insert(id);
    }

    /// Wake every idle unit in the tile and its occupied neighbours.
    pub(crate) fn wake_around(&mut self, tile: TileCoord) {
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
            self.wake(id);
        }
    }

    /// A walker entered `tile`, which the index does not hold: wake the bodies
    /// in it and its eight neighbours, so a working villager beside the walker's
    /// way gives it room on its next visit.
    pub(crate) fn wake_beside(&mut self, tile: TileCoord) {
        for at in std::iter::once(tile).chain(adjacent(tile)) {
            let Some(cell) = self.cells.get(&key(at)) else {
                continue;
            };
            if cell.units.len() <= NEAR_WINDOW {
                for &id in &cell.units {
                    self.dirty[id.0 as usize % 4].insert(id);
                }
            }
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

    /// The units to visit this tick: every woken one. A unit is woken when it
    /// arrives, is born or is pushed beside others, and keeps itself awake while
    /// it moves or is blocked, so a settled crowd costs nothing and a stacked
    /// one costs work in proportion to its overlaps.
    pub(crate) fn take_woken(&mut self, phase: usize) -> Vec<EntityId> {
        let batch: Vec<_> = std::mem::take(&mut self.dirty[phase]).into_iter().collect();
        #[cfg(test)]
        {
            self.woken_visits = batch.len();
        }
        batch
    }

    pub(crate) fn insert(&mut self, id: EntityId, tile: TileCoord) {
        if self.contains(id) {
            return;
        }
        self.place(id, tile);
        if self
            .cells
            .get(&key(tile))
            .is_some_and(|c| c.units.len() > 1 || c.adjacent != 0)
        {
            self.wake(id);
        }
        self.wake_around(tile);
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
        if cell.units.len() != 1 {
            return;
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
            cell.adjacent |= 1 << (7 - direction);
        }
        self.cells
            .get_mut(&key(tile))
            .expect("inserted tile")
            .adjacent = occupied;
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
        self.dirty[id.0 as usize % 4].remove(&id);
        if cell.units.is_empty() {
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
            }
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
                neighbour.adjacent |= 1 << (7 - direction);
            }
            let busy = cell.adjacent != 0;
            self.cells.insert(key(to), cell);
            if busy {
                self.wake(id);
            }
            self.wake_around(to);
            return;
        }
        self.remove(id, from);
        self.insert(id, to);
    }
}
