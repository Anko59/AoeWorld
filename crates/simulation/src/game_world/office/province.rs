use super::{GameWorld, Territory, TileCoord};
use aoe_map::{CHUNK_TILES, ProvinceAtlas, ProvinceCrossing};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug)]
struct Run {
    start: u16,
    end: u16,
    province: u64,
}

/// Immutable settlement inputs kept with the atlas, never scanned from terrain on a tick.
#[derive(Debug)]
pub(super) struct Settlement {
    pub area: u32,
    pub resources: [u64; 4],
    pub centres: Vec<TileCoord>,
    /// An actual province tile on each exposed chunk edge or irregular shore.
    pub borders: Vec<TileCoord>,
}

/// One entry per atlas run. Do not expand an atlas into a tile-sized grid.
#[derive(Debug, Default)]
pub(crate) struct Provinces {
    chunks_across: i32,
    side: i32,
    chunks: BTreeMap<u32, Vec<Run>>,
    seats: BTreeMap<u64, TileCoord>,
    settlements: BTreeMap<u64, Settlement>,
    crossings: BTreeMap<u64, Vec<(u64, ProvinceCrossing)>>,
}

impl GameWorld {
    /// Installs the immutable layer at world creation, before placing offices.
    pub fn install_provinces(&mut self, atlas: ProvinceAtlas) {
        let mut chunks = BTreeMap::<_, Vec<Run>>::new();
        let mut seats = BTreeMap::new();
        let mut settlements = BTreeMap::new();
        let mut crossings = BTreeMap::new();
        let chunks_across = (atlas.side + CHUNK_TILES - 1) / CHUNK_TILES;
        for province in atlas.provinces {
            // One search anchor per occupied chunk, independent of run fragmentation.
            let mut cells: Vec<_> = province.runs.iter().map(|r| r.chunk as i32).collect();
            cells.sort_unstable();
            cells.dedup();
            let borders = border_tiles(&province, chunks_across);
            let centre = |c| c * CHUNK_TILES + CHUNK_TILES / 2;
            let centres = cells
                .into_iter()
                .map(|c| TileCoord::new(centre(c % chunks_across), centre(c / chunks_across)))
                .collect();
            seats.insert(province.id, province.seat);
            settlements.insert(
                province.id,
                Settlement {
                    area: province.area,
                    resources: province.resources,
                    centres,
                    borders,
                },
            );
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
            settlements,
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

    pub(super) fn settlement(&self, province: u64) -> Option<&Settlement> {
        self.settlements.get(&province)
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

/// One pass over the atlas at installation. Partial chunks already have
/// a boundary, so take a run endpoint on the province's side of it.
fn border_tiles(province: &aoe_map::Province, across: i32) -> Vec<TileCoord> {
    let n = CHUNK_TILES;
    let mut cells = BTreeMap::new();
    for run in &province.runs {
        let c = run.chunk as i32;
        let key = (c % across, c / across);
        let edge = if run.start > 0 {
            run.start
        } else {
            run.len - 1
        };
        cells
            .entry(key)
            .or_insert((run.len as i32 == n * n, i32::from(edge)));
    }
    let mut tiles = Vec::new();
    for (&(cx, cy), &(full, edge)) in &cells {
        let tile = |x, y| TileCoord::new(cx * n + x, cy * n + y);
        if !full {
            tiles.push(tile(edge % n, edge / n));
            continue;
        }
        let mid = n / 2;
        for (dx, dy, x, y) in [
            (-1, 0, 0, mid),
            (1, 0, n - 1, mid),
            (0, -1, mid, 0),
            (0, 1, mid, n - 1),
        ] {
            if !cells.contains_key(&(cx + dx, cy + dy)) {
                tiles.push(tile(x, y));
            }
        }
    }
    tiles
}

impl Provinces {
    pub(crate) fn storage_bytes(&self) -> usize {
        use crate::game_world::changes::memory::{tree, vector};
        tree(&self.chunks)
            + self.chunks.values().map(vector).sum::<usize>()
            + tree(&self.seats)
            + tree(&self.settlements)
            + self
                .settlements
                .values()
                .map(|s| vector(&s.centres) + vector(&s.borders))
                .sum::<usize>()
            + tree(&self.crossings)
            + self.crossings.values().map(vector).sum::<usize>()
    }
}
