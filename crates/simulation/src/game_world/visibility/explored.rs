//! Fog exploration and persistence of last sightings.
use super::GameWorld;
use crate::game_world::parallel::par_map_each;
use crate::game_world::snapshot::{BuildingMemoryRecord, BuildingRecord};
use aoe_core::{PlayerId, TileCoord, TileRect};

/// One player's explored 32x32-tile chunks with their bitsets.
pub type ExploredChunks = Vec<((i32, i32), [u64; 16])>;

impl GameWorld {
    /// One bitmap lookup to skip a wholly unknown chunk before inspecting sites.
    pub(in crate::game_world) fn explored_chunk_at(
        &self,
        player: PlayerId,
        tile: TileCoord,
    ) -> bool {
        self.vision.disabled
            || self
                .vision
                .players
                .get(&player)
                .is_some_and(|v| v.explored.contains_key(&super::state::address(tile).0))
    }

    /// The explored tiles of one 32x32 chunk, a row in every word half; `None`
    /// when `player` knows nothing of it.
    pub(crate) fn explored_chunk(&self, player: PlayerId, chunk: (i32, i32)) -> Option<&[u64; 16]> {
        self.vision.players.get(&player)?.explored.get(&chunk)
    }

    /// Visit unexplored ground with one bitmap lookup per intersecting fog chunk.
    pub(crate) fn for_each_unexplored(
        &self,
        player: PlayerId,
        rect: TileRect,
        mut visit: impl FnMut(TileCoord),
    ) {
        if self.vision.disabled || rect.width() <= 0 || rect.height() <= 0 {
            return;
        }
        const SIDE: i32 = u32::BITS as i32;
        let vision = self.vision.players.get(&player);
        let (first, _, _) = super::state::address(rect.min);
        let last_tile = TileCoord::new(rect.max.x - 1, rect.max.y - 1);
        let (last, _, _) = super::state::address(last_tile);
        for cy in first.1..=last.1 {
            let y = cy * SIDE;
            let rows = rect.min.y.max(y) - y..rect.max.y.min(y + SIDE) - y;
            for cx in first.0..=last.0 {
                let x = cx * SIDE;
                let left = rect.min.x.max(x) - x;
                let right = rect.max.x.min(x + SIDE) - x;
                let columns = (u32::MAX << left) & (u32::MAX >> (SIDE - right));
                // The two 32-tile rows in each word store all explored ground,
                // including tiles that are still visible.
                let bits = vision.and_then(|vision| vision.explored.get(&(cx, cy)));
                for row in rows.clone() {
                    let explored = bits.map_or(0, |bits| {
                        (bits[row as usize / 2] >> ((row % 2) * SIDE)) as u32
                    });
                    let mut unseen = columns & !explored;
                    while unseen != 0 {
                        visit(TileCoord::new(x + unseen.trailing_zeros() as i32, y + row));
                        unseen &= unseen - 1;
                    }
                }
            }
        }
    }

    pub(crate) fn explored_records(&self) -> Vec<(PlayerId, ExploredChunks)> {
        self.vision
            .players
            .iter()
            .filter(|(_, vision)| !vision.explored.is_empty())
            .map(|(player, vision)| {
                (
                    *player,
                    vision
                        .explored_chunks()
                        .into_iter()
                        .map(|(at, bits)| (*at, *bits))
                        .collect(),
                )
            })
            .collect()
    }

    /// Marks the tiles explored again, as seen and then out of sight, so the
    /// strategic overview remembers them too. Call before any unit is placed.
    pub(crate) fn restore_explored(&mut self, records: &[(PlayerId, ExploredChunks)]) {
        let (width, height) = (self.config.width_tiles, self.config.height_tiles);
        for (player, chunks) in records {
            let vision = self.vision.players.entry(*player).or_default();
            // Bumped first, so the fog stamps below carry the new revision.
            vision.revision += 1;
            vision.reset_stamp = vision.revision;
            for ((cx, cy), bits) in chunks {
                for index in 0..1024_i32 {
                    if bits[(index / 64) as usize] & (1_u64 << (index % 64)) == 0 {
                        continue;
                    }
                    let tile = TileCoord::new(cx * 32 + index % 32, cy * 32 + index / 32);
                    if tile.x >= width || tile.y >= height {
                        continue;
                    }
                    vision.set_explored(tile);
                    vision.touch_overview(tile, true, width, height);
                    vision.touch_overview(tile, false, width, height);
                }
            }
        }
    }

    /// What each player remembers and a load cannot find out again. With fog,
    /// sight brings back the player's own buildings and those in view. Without
    /// it nothing refreshes a memory, so a save keeps all of it (#3012).
    pub(crate) fn building_memory_records(&self) -> Vec<BuildingMemoryRecord> {
        let players: Vec<_> = self.vision.players.iter().collect();
        let records = par_map_each(&players, |&(&viewer, vision)| {
            let buildings: Vec<_> = vision
                .remembered
                .values()
                .filter(|building| {
                    self.vision.disabled
                        || building.player != viewer
                            && !self
                                .vision
                                .building_watchers
                                .get(&building.id)
                                .is_some_and(|watched| watched.watchers.contains(&viewer))
                })
                .map(|building| BuildingRecord::from(building.as_ref()))
                .collect();
            (!buildings.is_empty()).then(|| BuildingMemoryRecord {
                viewer,
                buildings,
                ghosts: vision.ghost_order.iter().copied().collect(),
            })
        });
        records.into_iter().flatten().collect()
    }

    /// Seed memory before rebuilding current sight so a newly visible site
    /// refreshes a live building or clears a ghost through the usual path.
    pub(crate) fn restore_building_memory(&mut self, records: &[BuildingMemoryRecord]) {
        for record in records {
            let vision = self.vision.players.entry(record.viewer).or_default();
            for sighting in &record.buildings {
                vision
                    .remembered
                    .insert(sighting.id, std::sync::Arc::new(sighting.last_sighting()));
                vision.changed.insert(sighting.id);
            }
            for id in &record.ghosts {
                if let Some(building) = vision.remembered.get(id) {
                    vision.haunt(*id, building.footprint);
                }
            }
        }
    }
}
