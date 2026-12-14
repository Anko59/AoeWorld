use super::{GameWorld, Territory, TileCoord};
use aoe_map::{CHUNK_TILES, ProvinceAtlas, ProvinceCrossing};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
struct Run {
    start: u16,
    end: u16,
    province: u64,
}

/// One entry per atlas run. Do not expand an atlas into a tile-sized grid.
#[derive(Debug, Default)]
pub(crate) struct Provinces {
    chunks_across: i32,
    side: i32,
    chunks: BTreeMap<u32, Vec<Run>>,
    seats: BTreeMap<u64, TileCoord>,
    resources: BTreeMap<u64, [u64; 4]>,
    crossings: BTreeMap<u64, Vec<(u64, ProvinceCrossing)>>,
}

impl GameWorld {
    /// Installs the immutable layer at world creation, before placing offices.
    pub fn install_provinces(&mut self, atlas: ProvinceAtlas) {
        let mut chunks = BTreeMap::<_, Vec<Run>>::new();
        let mut seats = BTreeMap::new();
        let mut resources = BTreeMap::new();
        let mut crossings = BTreeMap::new();
        let chunks_across = (atlas.side + CHUNK_TILES - 1) / CHUNK_TILES;
        for province in atlas.provinces {
            seats.insert(province.id, province.seat);
            resources.insert(province.id, province.resources);
            crossings.insert(
                province.id,
                province
                    .neighbors
                    .into_iter()
                    .filter_map(|neighbor| Some((neighbor.id, neighbor.crossing?)))
                    .collect(),
            );
            for run in province.runs {
                chunks.entry(run.chunk).or_default().push(Run {
                    start: run.start,
                    end: run.start + run.len,
                    province: province.id,
                });
            }
        }
        for runs in chunks.values_mut() {
            runs.sort_unstable_by_key(|run| run.start);
        }
        self.economy.provinces = Provinces {
            side: atlas.side,
            chunks_across,
            chunks,
            seats,
            resources,
            crossings,
        };
    }

    pub(in crate::game_world) fn office_territory(&self, seat: TileCoord) -> Territory {
        Territory {
            seat,
            province: self.economy.provinces.at(seat),
        }
    }
}

impl Provinces {
    pub(crate) fn seat(&self, province: u64) -> Option<TileCoord> {
        self.seats.get(&province).copied()
    }

    /// Initial land resource amounts (food, wood, gold, stone) of a province.
    pub(crate) fn resources(&self, province: u64) -> [u64; 4] {
        self.resources.get(&province).copied().unwrap_or_default()
    }

    pub(crate) fn crossings(&self, province: u64) -> &[(u64, ProvinceCrossing)] {
        self.crossings.get(&province).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn contains(&self, province: Option<u64>, tile: TileCoord) -> bool {
        province.is_none() || self.at(tile) == province
    }

    /// The provinces with a run in chunk (`cx`, `cy`).
    pub(in crate::game_world) fn in_chunk(
        &self,
        cx: i32,
        cy: i32,
    ) -> impl Iterator<Item = u64> + '_ {
        let inside = (0..self.chunks_across).contains(&cx) && (0..self.chunks_across).contains(&cy);
        inside
            .then(|| self.chunks.get(&((cy * self.chunks_across + cx) as u32)))
            .flatten()
            .into_iter()
            .flatten()
            .map(|run| run.province)
    }

    pub(in crate::game_world) fn at(&self, tile: TileCoord) -> Option<u64> {
        if !(0..self.side).contains(&tile.x) || !(0..self.side).contains(&tile.y) {
            return None;
        }
        let chunk = tile.y / CHUNK_TILES * self.chunks_across + tile.x / CHUNK_TILES;
        let local = (tile.y % CHUNK_TILES * CHUNK_TILES + tile.x % CHUNK_TILES) as u16;
        let runs = self.chunks.get(&(chunk as u32))?;
        let prior = runs
            .partition_point(|run| run.start <= local)
            .checked_sub(1)?;
        let run = runs[prior];
        (local < run.end).then_some(run.province)
    }
}
