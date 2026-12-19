//! Frozen, four-connected land regions. This layer is independent of play state.
use crate::{CHUNK_TILES, EnvironmentPageError, MapChunkGenerator};
use aoe_core::TileCoord;
use serde::{Deserialize, Serialize};

mod clip;
mod generate;
mod view;
mod wire;

pub use view::{ProvinceLabel, ProvinceView};
pub use wire::{MAX_PROVINCE_ATLAS_BYTES, MAX_PROVINCE_VIEW_BYTES, ProvinceFileError};

const CHUNK_AREA: i32 = CHUNK_TILES * CHUNK_TILES;
const TARGET_AREA: u32 = 160_000;
const MIN_AREA: u32 = TARGET_AREA / 2;
const MAX_AREA: u32 = 300_000;
const MAX_SPAN: i32 = 1_024;
const MATERIALS: usize = crate::GroundMaterial::Gravel as usize + 1;

/// Required manifest field. Files are stored beside the environmental pages,
/// under the same package identity, and produced before the manifest is published.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProvinceLayout {
    ChunkRuns,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProvinceAtlas {
    pub side: i32,
    pub provinces: Vec<Province>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Province {
    /// One-based row-major index of the first land tile of the province.
    pub id: u64,
    pub area: u32,
    pub centre: TileCoord,
    pub seat: TileCoord,
    pub harbour: Option<TileCoord>,
    /// Tile counts in GroundMaterial discriminant order.
    pub terrain: [u32; MATERIALS],
    /// Initial land resource amounts in ResourceKind discriminant order.
    pub resources: [u64; 4],
    pub runs: Vec<ChunkRun>,
    pub neighbors: Vec<ProvinceNeighbor>,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum CrossingKind {
    Pass,
    Ford,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProvinceNeighbor {
    pub id: u64,
    /// Absent if the shared boundary has no natural land crossing.
    pub crossing: Option<ProvinceCrossing>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ProvinceCrossing {
    pub from: TileCoord,
    pub to: TileCoord,
    pub kind: CrossingKind,
    /// Nominal travel time via this crossing on the package's terrain.
    pub walking_seconds: u32,
}

/// Run within a chunk, in row-major tile order. Full chunks take one run.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ChunkRun {
    pub chunk: u32,
    pub start: u16,
    pub len: u16,
}

impl ChunkRun {
    pub fn tiles(self, side: i32) -> impl DoubleEndedIterator<Item = TileCoord> {
        let chunks = (side + CHUNK_TILES - 1) / CHUNK_TILES;
        (i32::from(self.start)..i32::from(self.start) + i32::from(self.len)).map(move |local| {
            TileCoord::new(
                (self.chunk as i32 % chunks) * CHUNK_TILES + local % CHUNK_TILES,
                (self.chunk as i32 / chunks) * CHUNK_TILES + local / CHUNK_TILES,
            )
        })
    }
}

/// All four neighbors in a stable order.
fn neighbors(at: TileCoord) -> [TileCoord; 4] {
    [
        TileCoord::new(at.x, at.y - 1),
        TileCoord::new(at.x - 1, at.y),
        TileCoord::new(at.x + 1, at.y),
        TileCoord::new(at.x, at.y + 1),
    ]
}

fn tile_order(side: i32, tile: TileCoord) -> u64 {
    tile.y as u64 * side as u64 + tile.x as u64 + 1
}

impl ProvinceAtlas {
    pub fn generate(
        generator: &MapChunkGenerator,
        workers: usize,
        cancelled: &(dyn Fn() -> bool + Sync),
    ) -> Result<Self, EnvironmentPageError> {
        generate::run(generator, workers, cancelled)
    }
}

#[cfg(test)]
mod tests;
