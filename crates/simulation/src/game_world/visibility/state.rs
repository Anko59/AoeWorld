//! Per-player sight storage: exploration bitsets, dense visible counters and
//! the strategic overview. No allocation or iteration depends on map area.
mod transfer;

use super::TileVisibility;
use crate::game_world::IdList;
use aoe_core::{ChunkCoord, EntityId, PlayerId, TileCoord, TileRect};
use std::collections::{BTreeMap, HashMap, VecDeque};

type Tiles = std::hash::BuildHasherDefault<super::TileHasher>;

#[derive(Debug, Default)]
pub(super) struct PlayerVision {
    pub(super) changed_chunks: Vec<(i32, i32)>,
    pub(super) viewer_changes: Vec<((i32, i32), bool)>,
    pub(super) scouts: super::observers::Scouts,
    // 32x32 bits, allocated only after a tile in the chunk was observed.
    // Read by tile; walked in order only through `explored_chunks`.
    pub(super) explored: aoe_map::FastMap<(i32, i32), [u64; 16]>,
    // Only currently visible tiles carry reference counts, as dense 32x32
    // counters per chunk. Overlapping LOS cannot turn a tile fogged when just
    // one observer leaves.
    // Point lookups and edits only, never iterated: a tile hash instead of
    // an ordered tree on every sight change and query.
    pub(super) visible: HashMap<(i32, i32), VisibleChunk, Tiles>,
    pub(super) visible_tiles: usize,
    // A player's sightings are scattered across the whole ID space. Keep
    // one record per sighting, with only pointers in spare tree slots.
    pub(super) remembered: BTreeMap<EntityId, std::sync::Arc<crate::GameBuilding>>,
    /// Buildings whose entry in `remembered` was added, changed or dropped
    /// since a consumer last took the list. Never hashed.
    pub(super) changed: IdList,
    /// Remembered buildings that no longer exist, by footprint tile. Seeing
    /// any of those tiles again ends the memory. Derived; never hashed.
    pub(super) ghost_tiles: aoe_map::FastMap<TileCoord, Vec<EntityId>>,
    pub(super) ghost_sites: BTreeMap<EntityId, TileRect>,
    pub(super) ghost_order: VecDeque<EntityId>,
    pub(super) tile_work: u64,
    pub(super) overview: Overview,
    pub(super) resources: BTreeMap<u64, u16>,
    /// Bumped whenever this player's own line of sight changes.
    pub(super) revision: u64,
    /// Derived fog delivery stamp, never hashed.
    pub(super) building_loss_revision: u64,
    /// Derived, never hashed: the `revision` at which each 32x32 chunk's
    /// explored or visible state last changed, at which the overview was last
    /// touched, and at which everything was reset. A fog view of a region
    /// whose chunks and overview are older than the view equals it.
    pub(super) fog_stamps: HashMap<(i32, i32), u64, Tiles>,
    pub(super) overview_stamp: u64,
    pub(super) reset_stamp: u64,
    /// Derived, never hashed: the `revision` at which a 32x32 chunk last
    /// gained an explored tile. Explored ground only ever grows.
    pub(super) explored_stamps: HashMap<(i32, i32), u64, Tiles>,
}

#[derive(Debug)]
pub(super) struct VisibleChunk {
    // Visibility reads only need to distinguish zero from nonzero. Even a
    // stack of thousands keeps that test to one byte and one load.
    pub(super) counts: Box<[u8; 1024]>,
    excess: Option<Box<[u32; 1024]>>,
    occupied: usize,
}

/// Per-pixel overview counts, dense per 256-pixel row and allocated on first
/// touch. Once touched, a pixel stays listed even when its count returns to
/// zero, so the reported set never depends on how counts moved since.
#[derive(Debug, Default)]
pub(super) struct Overview {
    rows: Vec<Option<OverviewRow>>,
}

#[derive(Debug)]
struct OverviewRow {
    counts: std::boxed::Box<[u32]>,
    touched: [u64; 4],
}

impl Overview {
    fn row(&mut self, row: usize) -> &mut OverviewRow {
        while self.rows.len() <= row {
            self.rows.push(None);
        }
        self.rows[row].get_or_insert_with(|| OverviewRow {
            counts: vec![0; 256].into_boxed_slice(),
            touched: [0; 4],
        })
    }

    /// True when the pixel's reported state changed: first touched, or its
    /// count left or reached zero.
    pub(super) fn touch(&mut self, pixel: u16, add: bool) -> bool {
        let (row, column) = (usize::from(pixel) / 256, usize::from(pixel) % 256);
        let row = self.row(row);
        let before = row.counts[column];
        if add {
            row.counts[column] += 1;
        } else {
            row.counts[column] -= 1;
        }
        let (word, bit) = (column / 64, 1 << (column % 64));
        let first = row.touched[word] & bit == 0;
        row.touched[word] |= bit;
        first || (before == 0) != (row.counts[column] == 0)
    }

    pub(super) fn clear_counts(&mut self) {
        for row in self.rows.iter_mut().flatten() {
            row.counts = vec![0; 256].into_boxed_slice();
        }
    }

    /// Every touched pixel in ascending order with its current state.
    pub(super) fn states(&self) -> Vec<(u16, u8)> {
        // Reserve the one buffer that goes to the viewer. Iterate only the
        // set bits, lowest first, without a temporary list for each row.
        let count = self
            .rows
            .iter()
            .flatten()
            .flat_map(|row| row.touched)
            .map(|bits| bits.count_ones() as usize)
            .sum();
        let mut states = Vec::with_capacity(count);
        for (index, slot) in self.rows.iter().enumerate() {
            let Some(row) = slot else { continue };
            for (word, mut bits) in row.touched.into_iter().enumerate() {
                while bits != 0 {
                    let column = word * 64 + bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    let pixel = (index * 256 + column) as u16;
                    states.push((pixel, 1 + u8::from(row.counts[column] != 0)));
                }
            }
        }
        states
    }
}

pub(super) fn address(tile: TileCoord) -> ((i32, i32), usize, u64) {
    let index = (tile.y.rem_euclid(32) * 32 + tile.x.rem_euclid(32)) as usize;
    (
        (tile.x.div_euclid(32), tile.y.div_euclid(32)),
        index / 64,
        1 << (index % 64),
    )
}

pub(super) fn counter_index(tile: TileCoord) -> ((i32, i32), usize) {
    let index = (tile.y.rem_euclid(32) * 32 + tile.x.rem_euclid(32)) as usize;
    ((tile.x.div_euclid(32), tile.y.div_euclid(32)), index)
}

impl super::Vision {
    /// Whether any player sees `tile` now. With fog off everyone does.
    pub(crate) fn anyone_sees(&self, tile: TileCoord) -> bool {
        self.disabled
            || self
                .players
                .values()
                .any(|v| v.state(tile) == super::TileVisibility::Visible)
    }

    /// A counter chunk exists exactly while at least one tile is visible.
    /// A foreign unit in any other chunk cannot be seen, even on explored land.
    pub(crate) fn sees_chunk(&self, player: PlayerId, chunk: ChunkCoord) -> bool {
        const { assert!(aoe_core::SPATIAL_CHUNK_TILES == 32) };
        self.disabled
            || self
                .players
                .get(&player)
                .is_some_and(|v| v.visible.contains_key(&(chunk.x, chunk.y)))
    }
}

/// Every strategic pixel intersecting the tile, including tiles wider than a
/// pixel on supported small maps. Shared pixels retain reference counts.
pub(super) fn pixels(tile: i32, axis: i32) -> std::ops::Range<i64> {
    let (tile, axis) = (i64::from(tile), i64::from(axis));
    tile * 256 / axis..((tile + 1) * 256 + axis - 1) / axis
}

impl PlayerVision {
    /// Keeps a destroyed building's last sighting until its site is seen.
    pub(super) fn haunt(&mut self, id: EntityId, footprint: TileRect) {
        self.remove_ghost_site(id);
        while self.ghost_order.len() >= 4096 {
            if let Some(oldest) = self.ghost_order.front().copied() {
                self.exorcise(oldest);
            }
        }
        self.ghost_order.push_back(id);
        for y in footprint.min.y..footprint.max.y {
            for x in footprint.min.x..footprint.max.x {
                self.ghost_tiles
                    .entry(TileCoord::new(x, y))
                    .or_default()
                    .push(id);
            }
        }
        self.ghost_sites.insert(id, footprint);
    }

    /// Forgets a ghost whose site was just seen.
    pub(super) fn exorcise(&mut self, id: EntityId) {
        if self.remembered.remove(&id).is_some() {
            self.changed.insert(id);
        }
        self.remove_ghost_site(id);
    }

    fn remove_ghost_site(&mut self, id: EntityId) {
        let Some(footprint) = self.ghost_sites.remove(&id) else {
            return;
        };
        self.ghost_order.retain(|ghost| *ghost != id);
        for y in footprint.min.y..footprint.max.y {
            for x in footprint.min.x..footprint.max.x {
                let tile = TileCoord::new(x, y);
                if let Some(ids) = self.ghost_tiles.get_mut(&tile) {
                    ids.retain(|ghost| *ghost != id);
                    if ids.is_empty() {
                        self.ghost_tiles.remove(&tile);
                    }
                }
            }
        }
    }

    /// The explored chunks in ascending order.
    pub(super) fn explored_chunks(&self) -> Vec<(&(i32, i32), &[u64; 16])> {
        let mut chunks: Vec<_> = self.explored.iter().collect();
        chunks.sort_unstable_by_key(|(chunk, _)| **chunk);
        chunks
    }

    pub(super) fn state(&self, tile: TileCoord) -> TileVisibility {
        let (chunk, index) = counter_index(tile);
        if self
            .visible
            .get(&chunk)
            .is_some_and(|counters| counters.counts[index] > 0)
        {
            return TileVisibility::Visible;
        }
        let (chunk, word, mask) = address(tile);
        if self
            .explored
            .get(&chunk)
            .is_some_and(|bits| bits[word] & mask != 0)
        {
            TileVisibility::Explored
        } else {
            TileVisibility::Unexplored
        }
    }

    /// Raises one tile's reference count; true when the tile became visible.
    pub(super) fn raise_visible(&mut self, tile: TileCoord) -> bool {
        let (chunk, index) = counter_index(tile);
        let counters = self.visible.entry(chunk).or_insert_with(|| VisibleChunk {
            counts: Box::new([0; 1024]),
            excess: None,
            occupied: 0,
        });
        if counters.counts[index] == u8::MAX {
            counters.excess.get_or_insert_with(|| Box::new([0; 1024]))[index] += 1;
            return false;
        }
        counters.counts[index] += 1;
        let fresh = counters.counts[index] == 1;
        if fresh {
            if counters.occupied == 0 {
                self.viewer_changes.push((chunk, true));
            }
            counters.occupied += 1;
            self.note_chunk(chunk);
            self.visible_tiles += 1;
            self.fog_stamps.insert(chunk, self.revision);
        }
        fresh
    }

    /// Drops one reference; true when the tile stopped being visible.
    pub(super) fn lower_visible(&mut self, tile: TileCoord) -> bool {
        let (chunk, index) = counter_index(tile);
        let Some(counters) = self.visible.get_mut(&chunk) else {
            return false;
        };
        if counters.counts[index] == 0 {
            return false;
        }
        if counters.counts[index] == u8::MAX
            && let Some(excess) = &mut counters.excess
            && excess[index] != 0
        {
            excess[index] -= 1;
            return false;
        }
        counters.counts[index] -= 1;
        if counters.counts[index] == 0 {
            counters.occupied -= 1;
            self.visible_tiles -= 1;
            self.fog_stamps.insert(chunk, self.revision);
            if counters.occupied == 0 {
                self.visible.remove(&chunk);
                self.viewer_changes.push((chunk, false));
            }
            return true;
        }
        false
    }

    pub(super) fn set_explored(&mut self, tile: TileCoord) {
        let (chunk, word, mask) = address(tile);
        let bits = &mut self.explored.entry(chunk).or_insert([0; 16])[word];
        if *bits & mask == 0 {
            *bits |= mask;
            self.fog_stamps.insert(chunk, self.revision);
            self.explored_stamps.insert(chunk, self.revision);
        }
    }

    /// The newest explored-ground change among the chunks `rect` touches.
    pub(super) fn explored_stamp(&self, rect: TileRect) -> u64 {
        let (min, max) = (address(rect.min).0, address(rect.max).0);
        (min.1..=max.1)
            .flat_map(|y| (min.0..=max.0).map(move |x| (x, y)))
            .filter_map(|chunk| self.explored_stamps.get(&chunk).copied())
            .max()
            .unwrap_or(0)
    }

    /// Whether the fog of `rect` (its explored and visible tiles, and the
    /// overview) may differ from what it was at revision `since`.
    pub(super) fn fog_changed_since(&self, rect: TileRect, since: u64) -> bool {
        if self.reset_stamp > since || self.overview_stamp > since {
            return true;
        }
        let (min, max) = (address(rect.min).0, address(rect.max).0);
        (min.1..=max.1).any(|y| {
            (min.0..=max.0).any(|x| self.fog_stamps.get(&(x, y)).is_some_and(|at| *at > since))
        })
    }

    pub(super) fn touch_overview(&mut self, tile: TileCoord, add: bool, width: i32, height: i32) {
        for y in pixels(tile.y, height) {
            for x in pixels(tile.x, width) {
                if self.overview.touch((y * 256 + x) as u16, add) {
                    self.overview_stamp = self.revision;
                }
            }
        }
    }
}

impl super::Vision {
    pub(crate) fn storage_bytes(
        &self,
        out: &mut BTreeMap<&'static str, usize>,
        live: impl Fn(&crate::GameBuilding) -> bool,
    ) {
        use crate::game_world::changes::memory::{deque, hash, tree, vector};
        let mut visible = 0;
        let mut explored = 0;
        let mut remembered = 0;
        // The live store already charged shared records. Several players
        // can also hold the same old sighting after a building changed.
        let mut old = std::collections::HashSet::new();
        let mut resources = 0;
        let mut overview = 0;
        for player in self.players.values() {
            visible += hash(&player.visible) + player.scouts.storage_bytes();
            for chunk in player.visible.values() {
                visible += std::mem::size_of_val(chunk.counts.as_ref())
                    + chunk.excess.as_deref().map_or(0, std::mem::size_of_val);
            }
            explored +=
                hash(&player.explored) + hash(&player.fog_stamps) + hash(&player.explored_stamps);
            let rows = &player.overview.rows;
            overview += vector(rows)
                + rows
                    .iter()
                    .flatten()
                    .map(|r| std::mem::size_of_val(r.counts.as_ref()))
                    .sum::<usize>();
            resources += tree(&player.resources);
            remembered += player.changed.storage_bytes()
                + tree(&player.remembered)
                + player
                    .remembered
                    .values()
                    .filter(|b| !live(b) && old.insert(std::sync::Arc::as_ptr(b)))
                    .map(|b| {
                        size_of::<crate::GameBuilding>()
                            + 2 * size_of::<usize>()
                            + deque(&b.production_queue)
                            + vector(&b.garrison)
                    })
                    .sum::<usize>()
                + tree(&player.ghost_sites)
                + hash(&player.ghost_tiles)
                + player.ghost_tiles.values().map(vector).sum::<usize>()
                + deque(&player.ghost_order);
        }
        out.insert("vision_visible", visible);
        out.insert("vision_explored", explored);
        out.insert("vision_overview", overview);
        out.insert("remembered_buildings", remembered);
        out.insert("remembered_resources", resources);
        out.insert(
            "vision_index",
            self.observers.storage_bytes()
                + tree(&self.players)
                + hash(&self.building_at_tile)
                + self.building_watchers.storage_bytes()
                + self
                    .building_watchers
                    .values()
                    .map(|w| w.watchers.storage_bytes())
                    .sum::<usize>()
                + self.building_cells.storage_bytes()
                + self.building_chunks.storage_bytes()
                + self.dirty_buildings.storage_bytes()
                + self.all_changed.as_ref().map_or(0, IdList::storage_bytes)
                + hash(&self.private_foundations)
                + self
                    .private_foundations
                    .values()
                    .map(crate::game_world::changes::memory::vector)
                    .sum::<usize>(),
        );
    }
}
