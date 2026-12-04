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
    crossings: BTreeMap<u64, Vec<(u64, ProvinceCrossing)>>,
    survey_stops: BTreeMap<u64, Vec<TileCoord>>,
}

impl GameWorld {
    /// Installs the immutable layer at world creation, before placing offices.
    pub fn install_provinces(&mut self, atlas: ProvinceAtlas) {
        let mut chunks = BTreeMap::<_, Vec<Run>>::new();
        let mut seats = BTreeMap::new();
        let mut crossings = BTreeMap::new();
        let chunks_across = (atlas.side + CHUNK_TILES - 1) / CHUNK_TILES;
        let mut survey_stops = BTreeMap::new();
        for province in atlas.provinces {
            let mut stops = BTreeMap::new();
            seats.insert(province.id, province.seat);
            crossings.insert(
                province.id,
                province
                    .neighbors
                    .into_iter()
                    .filter_map(|neighbor| Some((neighbor.id, neighbor.crossing?)))
                    .collect(),
            );
            for run in province.runs {
                if run.len != 0 {
                    let middle = ((CHUNK_TILES / 2) * (CHUNK_TILES + 1)) as u16;
                    let sample = middle.clamp(run.start, run.start + run.len - 1);
                    let chunk = run.chunk as i32;
                    let tile = TileCoord::new(
                        (chunk % chunks_across) * CHUNK_TILES + i32::from(sample) % CHUNK_TILES,
                        (chunk / chunks_across) * CHUNK_TILES + i32::from(sample) / CHUNK_TILES,
                    );
                    let distance = middle.abs_diff(sample);
                    let best = stops.entry(run.chunk).or_insert((distance, tile));
                    *best = (*best).min((distance, tile));
                }
                chunks.entry(run.chunk).or_default().push(Run {
                    start: run.start,
                    end: run.start + run.len,
                    province: province.id,
                });
            }
            survey_stops.insert(
                province.id,
                stops.into_values().map(|(_, tile)| tile).collect(),
            );
        }
        for runs in chunks.values_mut() {
            runs.sort_unstable_by_key(|run| run.start);
        }
        self.economy.provinces = Provinces {
            side: atlas.side,
            chunks_across,
            chunks,
            seats,
            crossings,
            survey_stops,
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
    pub(super) fn seat(&self, province: u64) -> Option<TileCoord> {
        self.seats.get(&province).copied()
    }

    pub(crate) fn crossings(&self, province: u64) -> &[(u64, ProvinceCrossing)] {
        self.crossings.get(&province).map_or(&[], Vec::as_slice)
    }

    pub(super) fn survey_stops(&self, province: u64) -> &[TileCoord] {
        self.survey_stops.get(&province).map_or(&[], Vec::as_slice)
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
