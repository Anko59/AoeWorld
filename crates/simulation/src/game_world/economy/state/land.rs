//! One physical land sample serves the tile and all incoming and outgoing
//! steps. The cache holds immutable answers until the next collision change.
//! A tag and its answer are published in one atomic word, so racing fills
//! or eviction can only cause a miss. No lock is taken on movement reads.
use crate::{GameWorld, Terrain};
use aoe_core::{TileCoord, TileRect};
use aoe_map::EnvironmentPageError;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

const PRESENT: u64 = 1 << 63;
const SURFACE: u64 = 1 << 16;
const OPEN: u64 = 1 << 17;
const DECK: u64 = 1 << 18;
const MUD: u64 = 1 << 19;
const ANSWER: u64 = (1 << 20) - 1;

#[derive(Debug, Default)]
pub(crate) struct Land {
    slots: OnceLock<Box<[AtomicU64]>>,
}

/// The low 16 bits hold the signed level. SURFACE describes the immutable
/// edge endpoint. OPEN also accounts for the live overlay, independently of
/// a player's gate and construction reservations.
#[derive(Clone, Copy, Debug)]
pub(in crate::game_world::economy) struct Sample(u64);

impl Sample {
    #[inline]
    pub(in crate::game_world::economy) fn open(self) -> bool {
        self.0 & OPEN != 0
    }

    #[inline]
    pub(in crate::game_world::economy) fn deck(self) -> bool {
        self.0 & DECK != 0
    }

    /// The source may have become occupied. Only the destination must be
    /// free. Both endpoints still need walkable terrain and compatible grade.
    #[inline]
    pub(in crate::game_world::economy) fn enters(self, to: Self) -> bool {
        self.0 & to.0 & SURFACE != 0 && to.open() && (self.0 as i16).abs_diff(to.0 as i16) <= 1
    }
}

impl Land {
    #[inline]
    fn address(slots: &[AtomicU64], t: TileCoord) -> (&AtomicU64, u64) {
        let x = t.x as u64;
        let y = t.y as u64;
        let key = x | (y << 21);
        // A diagonal step reads both endpoints and the two corners. Keep
        // nearby samples together in 4 by 2 blocks (eight atomic words).
        // Hash only the block, retaining the full tile tag on every slot.
        let block = (x >> 2) | ((y >> 1) << 19);
        let hash = block.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 32;
        let index = (hash << 3) | ((y & 1) << 2) | (x & 3);
        (
            &slots[index as usize & (slots.len() - 1)],
            PRESENT | (key << 20),
        )
    }

    pub(crate) fn invalidate(&mut self, area: TileRect) {
        let Some(slots) = self.slots.get_mut() else {
            return;
        };
        // A sample depends only on its own tile. Nobody retains the result
        // of a physical edge here. Planner masks invalidate their own halo.
        if i64::from(area.width()) * i64::from(area.height()) > slots.len() as i64 {
            self.clear();
            return;
        }
        for y in area.min.y.max(0)..area.max.y {
            for x in area.min.x.max(0)..area.max.x {
                let (slot, tag) = Self::address(slots, TileCoord::new(x, y));
                if slot.load(Relaxed) & !ANSWER == tag {
                    slot.store(0, Relaxed);
                }
            }
        }
    }

    pub(crate) fn clear(&mut self) {
        self.slots.take();
    }
}

impl GameWorld {
    /// Doors and road surveys ask the same question as `tile_passable`
    /// repeatedly. Read the walker's land sample and check live buildings.
    pub(in crate::game_world) fn cached_tile_passable(&self, tile: TileCoord) -> bool {
        !self.economy.blocked_tiles.contains(&tile)
            && self
                .unit_tile_passable(crate::UnitKind::Villager, tile, &|| false)
                .unwrap_or(false)
    }

    #[inline]
    pub(in crate::game_world::economy) fn land_sample(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Option<Sample>, EnvironmentPageError> {
        // The entire positive i32 sub-tile coordinate range fits 21 bits.
        if tile.x as u32 >= 1 << 21 || tile.y as u32 >= 1 << 21 {
            return Ok(None);
        }
        let slots = self.economy.land_samples.slots.get_or_init(|| {
            // Fit small maps in full. On large maps scale the cache
            // with a moving front eight chunks deep across the map's
            // equivalent square, independent of the number of orders.
            let tiles = self.config.width_tiles as u64 * self.config.height_tiles as u64;
            let front = tiles.isqrt() * 8 * aoe_map::CHUNK_TILES as u64;
            let len = tiles.min(front).next_power_of_two() as usize;
            (0..len).map(|_| AtomicU64::new(0)).collect()
        });
        let (slot, tag) = Land::address(slots, tile);
        let value = slot.load(Relaxed);
        if value & !ANSWER == tag {
            return Ok(Some(Sample(value)));
        }
        self.fill_land_sample(tile, cancelled, slot, tag)
    }

    #[inline(never)]
    fn fill_land_sample(
        &self,
        tile: TileCoord,
        cancelled: &dyn Fn() -> bool,
        slot: &AtomicU64,
        tag: u64,
    ) -> Result<Option<Sample>, EnvironmentPageError> {
        let Terrain::Map { generator, overlay } = &self.terrain else {
            return Ok(None);
        };
        let Some(cell) = generator.walk_at_with_cancel(tile, cancelled)? else {
            return Ok(None);
        };
        let deck = overlay.bridge_connections(tile).is_some();
        let open = (cell.passable || deck)
            && !overlay.blocks_tile(tile)
            && cell.node.is_none_or(|node| !overlay.blocks_node(node));
        let word = tag
            | u64::from(cell.game_height_level as u16)
            | (u64::from(cell.passable && cell.walkable_surface) * SURFACE)
            | (u64::from(open) * OPEN)
            | (u64::from(deck) * DECK)
            | (u64::from(cell.mud) * MUD);
        slot.store(word, Relaxed);
        Ok(Some(Sample(word)))
    }

    #[inline]
    pub(in crate::game_world::economy) fn land_step(
        &self,
        from: TileCoord,
        to: TileCoord,
    ) -> Result<bool, EnvironmentPageError> {
        let Some(b) = self.land_sample(to, &|| false)? else {
            return Ok(false);
        };
        if !b.open() || from.x.abs_diff(to.x) > 1 || from.y.abs_diff(to.y) > 1 {
            return Ok(false);
        }
        let Some(a) = self.land_sample(from, &|| false)? else {
            return self
                .terrain
                .crossable_with_cancel(from, to, self.config, &|| false);
        };
        if (a.deck() || b.deck())
            && let Terrain::Map { overlay, .. } = &self.terrain
        {
            return Ok(overlay.bridge_edge(from, to) == Some(true));
        }
        let corner = |x, y| {
            self.land_sample(TileCoord::new(x, y), &|| false)
                .map(|s| s.is_some_and(|s| a.enters(s)))
        };
        Ok(a.enters(b)
            && (from.x == to.x
                || from.y == to.y
                || (corner(to.x, from.y)? && corner(from.x, to.y)?)))
    }
}

impl Land {
    pub(crate) fn storage_bytes(&self) -> usize {
        self.slots
            .get()
            .map_or(0, |slots| std::mem::size_of_val(&**slots))
    }
}
