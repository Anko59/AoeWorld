//! The 8-tile cells that mirror every unit, for the animals' and the
//! fighters' looks at who stands near.
use super::{CELL_TILES, Wildlife, cell, cell_of, unit_key};
use crate::game_world::formation::look_chunks;
use crate::{GameUnit, GameWorld, UnitKind};
use aoe_core::{EntityId, PlayerId, SPATIAL_CHUNK_TILES, TileCoord, TileRect, WorldPosition};

/// Cells along one side of a spatial chunk.
const CHUNK_CELLS: i32 = SPATIAL_CHUNK_TILES / CELL_TILES;

/// A live unit mirrored into the wildlife cell grid, so animals can find
/// nearby units through point lookups instead of scanning the population.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CellUnit {
    pub(in crate::game_world) id: EntityId,
    pub(in crate::game_world) position: WorldPosition,
    pub(in crate::game_world) player: PlayerId,
    pub(in crate::game_world) kind: UnitKind,
    pub(super) alive: bool,
}

#[derive(Debug, Default)]
pub(super) struct CellUnits {
    pub(super) units: Vec<CellUnit>,
    pub(super) dead: usize,
    /// One owner present here and how many of the bodies are theirs: a cell
    /// of one player alone is passed over by that player's looks unread.
    owner: PlayerId,
    owned: usize,
}

impl CellUnits {
    pub(super) fn push(&mut self, unit: CellUnit) {
        if self.units.is_empty() {
            (self.owner, self.owned) = (unit.player, 0);
        }
        self.owned += usize::from(unit.player == self.owner);
        self.units.push(unit);
    }

    pub(super) fn swap_remove(&mut self, slot: usize) -> CellUnit {
        let gone = self.units.swap_remove(slot);
        self.owned -= usize::from(gone.player == self.owner);
        if self.owned == 0
            && let Some(first) = self.units.first().map(|u| u.player)
        {
            self.owner = first;
            self.owned = self.units.iter().filter(|u| u.player == first).count();
        }
        gone
    }

    fn holds_only(&self, player: PlayerId) -> bool {
        self.owner == player && self.owned == self.units.len()
    }
}

impl GameWorld {
    /// Calls `f` with every living body of a player hostile to `viewer` on
    /// the tiles of `area`, until it returns true. A chunk without a hostile
    /// body is passed over on the chunk census, its cells unread.
    pub(in crate::game_world) fn enemy_bodies_in(
        &self,
        viewer: PlayerId,
        area: TileRect,
        mut f: impl FnMut(&CellUnit) -> bool,
    ) -> bool {
        if area.max.x <= area.min.x || area.max.y <= area.min.y {
            return false;
        }
        let (first, last) = (
            cell_of(area.min),
            cell_of(TileCoord::new(area.max.x - 1, area.max.y - 1)),
        );
        // The cells of one chunk within the span, along one axis.
        let within = |chunk: i32, first: i32, last: i32| {
            first.max(chunk * CHUNK_CELLS)..=last.min((chunk + 1) * CHUNK_CELLS - 1)
        };
        for chunk in look_chunks(area, SPATIAL_CHUNK_TILES) {
            if !self.enemies_present(&self.chunks.presence, chunk, viewer) {
                continue;
            }
            for y in within(chunk.y, first.1, last.1) {
                for x in within(chunk.x, first.0, last.0) {
                    let Some(cell) = self.wildlife.unit_cells.get(&unit_key((x, y))) else {
                        continue;
                    };
                    if cell.holds_only(viewer) {
                        continue;
                    }
                    for u in &cell.units {
                        if u.player != viewer
                            && u.alive
                            && area.contains(u.position.tile_floor())
                            && self.is_enemy(viewer, u.player)
                            && f(u)
                        {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

/// A soldier set on a new place by its column.
pub(crate) struct Stride {
    pub(crate) index: usize,
    pub(crate) from: TileCoord,
    /// Its slot in the cell of `from`.
    pub(crate) cell_slot: usize,
    pub(crate) bucket: aoe_core::ChunkCoord,
    pub(crate) group: Option<EntityId>,
    pub(crate) after: GameUnit,
}

impl Wildlife {
    /// Moves the bodies between cells; returns the slots that changed.
    fn follow(&mut self, strides: &[Stride]) -> aoe_map::FastMap<EntityId, usize> {
        let mut slots = aoe_map::FastMap::<EntityId, usize>::default();
        for s in strides {
            let unit = &s.after;
            let (old, new) = (cell_of(s.from), cell(unit.position));
            let slot = slots.get(&unit.id).copied().unwrap_or(s.cell_slot);
            let Some(cell) = self.unit_cells.get_mut(&unit_key(old)) else {
                continue;
            };
            let Some(entry) = cell.units.get_mut(slot).filter(|u| u.id == unit.id) else {
                continue;
            };
            if old == new {
                entry.position = unit.position;
                continue;
            }
            let removed = cell.swap_remove(slot);
            cell.dead -= usize::from(!removed.alive);
            if let Some(displaced) = cell.units.get(slot) {
                slots.insert(displaced.id, slot);
            }
            if cell.units.is_empty() {
                self.unit_cells.remove(&unit_key(old));
            }
            self.wake_cell(new);
            let cell = self.unit_cells.entry(unit_key(new)).or_default();
            slots.insert(unit.id, cell.units.len());
            cell.push(CellUnit {
                position: unit.position,
                ..removed
            });
        }
        slots
    }
}

impl GameWorld {
    /// `track_unit_step` for many soldiers at once: the index of bodies and
    /// the cells the animals look at are written beside the rest.
    pub(crate) fn track_strides(&mut self, strides: &[Stride]) {
        if strides.len() < 24 {
            for stride in strides {
                let id = stride.after.id;
                self.track_unit_step(id, stride.from, &stride.after);
                if stride.from != stride.after.position.tile_floor() {
                    self.update_unit_vision(id);
                }
            }
            return;
        }
        let mut collisions = std::mem::take(&mut self.collisions);
        let mut wildlife = std::mem::take(&mut self.wildlife);
        let world = &mut *self;
        let fork = strides.len() >= 128;
        let (slots, ()) = crate::game_world::parallel::join(
            fork,
            || wildlife.follow(strides),
            || {
                crate::game_world::parallel::join(
                    fork,
                    || {
                        for s in strides {
                            let u = &s.after;
                            collisions.relocate(u.id, s.from, u.position, u.kind.is_naval());
                        }
                    },
                    || world.track_strides_elsewhere(strides),
                );
            },
        );
        self.collisions = collisions;
        self.wildlife = wildlife;
        for (id, slot) in slots {
            if let Some(&index) = self.lookup.get(&id) {
                self.units[index].wildlife_slot = slot;
            }
        }
    }

    fn track_strides_elsewhere(&mut self, strides: &[Stride]) {
        let world = &*self;
        let observers = crate::game_world::parallel::scan(strides, |s| {
            (s.after.position.tile_floor() != s.from).then(|| world.unit_observer(&s.after))
        });
        for (s, observer) in strides.iter().zip(observers) {
            let (unit, id, from) = (&s.after, s.after.id, s.from);
            let tile = unit.position.tile_floor();
            self.combat.quiet.wake(id);
            self.combat.healing.wake(id);
            let hurt = unit.hp > 0
                && unit.hp < unit.max_hp
                && !unit.kind.is_naval()
                && !unit.kind.is_siege();
            for at in std::iter::once(from).chain((tile != from).then_some(tile)) {
                if hurt {
                    self.combat.healing.notify(at);
                }
                self.economy.gatherers.notify_walkers_at(at);
                self.wake_queue_exits(at);
                self.wake_construction_at(at);
            }
            let chunk = aoe_core::ChunkCoord::from_position(unit.position);
            if s.bucket != chunk {
                self.move_bucket(s.index, chunk);
            }
            let Some(observer) = observer else {
                continue;
            };
            if self.formations.has_parked()
                && let Some(leader) = s.group
            {
                self.wake_parked_formation(leader);
            }
            if matches!(unit.kind, UnitKind::Villager | UnitKind::FishingShip)
                || self.tracks_castle_steps()
            {
                self.management_tile_changed(id);
            }
            if self.idle_spacing.contains(id) {
                self.idle_spacing.relocate(id, from, tile);
            } else if unit.moving {
                self.idle_spacing.wake_beside(tile);
            }
            self.combat
                .quiet
                .sighted(id, observer.map(|(_, _, los)| los));
            self.update_observer(id, observer);
        }
    }
}

impl Wildlife {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::IdList;
        use crate::game_world::changes::memory::{hash, set, tree, vector};
        self.animals.storage_bytes()
            + self.ranges.storage_bytes()
            + tree(&self.members)
            + self
                .members
                .values()
                .map(IdList::storage_bytes)
                .sum::<usize>()
            + tree(&self.cells)
            + self
                .cells
                .values()
                .map(IdList::storage_bytes)
                .sum::<usize>()
            + self.engaged.storage_bytes()
            + hash(&self.unit_cells)
            + self
                .unit_cells
                .values()
                .map(|cell| vector(&cell.units))
                .sum::<usize>()
            + self.hunts.storage_bytes()
            + set(&self.due)
            + self.carcass_patches.storage_bytes()
            + self.wakes.storage_bytes()
    }
}
