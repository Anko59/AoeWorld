use super::*;
use aoe_core::TileRect;
use std::collections::BTreeMap;

impl ProvinceAtlas {
    /// Retain the source partition and its crossings. Only sample local
    /// chunks, to census the resources and materials remaining in each part.
    pub fn clip(
        self,
        rect: TileRect,
        local: &MapChunkGenerator,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self, EnvironmentPageError> {
        let side = rect.width().max(rect.height());
        if !rect.valid(self.side, self.side) || local.width_tiles() != side {
            return Err(EnvironmentPageError::Invalid);
        }
        let across = (side + CHUNK_TILES - 1) / CHUNK_TILES;
        let source_across = (self.side + CHUNK_TILES - 1) / CHUNK_TILES;
        let rebase = |p: TileCoord| TileCoord::new(p.x - rect.min.x, p.y - rect.min.y);
        let mut ids = BTreeMap::new();
        let mut provinces = Vec::new();
        let mut chunks = BTreeMap::<u32, Vec<(usize, ChunkRun)>>::new();
        for mut province in self.provinces {
            if cancelled() {
                return Err(EnvironmentPageError::Cancelled);
            }
            let mut cells = Vec::new();
            for run in std::mem::take(&mut province.runs) {
                let x = run.chunk as i32 % source_across * CHUNK_TILES;
                let y = run.chunk as i32 / source_across * CHUNK_TILES;
                if x >= rect.max.x
                    || y >= rect.max.y
                    || x + CHUNK_TILES <= rect.min.x
                    || y + CHUNK_TILES <= rect.min.y
                {
                    continue;
                }
                for p in run
                    .tiles(self.side)
                    .filter(|p| rect.contains(*p))
                    .map(rebase)
                {
                    let chunk = p.y / CHUNK_TILES * across + p.x / CHUNK_TILES;
                    let offset = p.y % CHUNK_TILES * CHUNK_TILES + p.x % CHUNK_TILES;
                    cells.push((chunk as u32, offset as u16, p));
                }
            }
            let Some(&(_, _, first)) = cells.iter().min_by_key(|c| tile_order(side, c.2)) else {
                continue;
            };
            let id = tile_order(side, first);
            ids.insert(province.id, id);
            province.id = id;
            province.area = cells.len() as u32;
            province.terrain.fill(0);
            province.resources.fill(0);
            province.harbour = province.harbour.filter(|p| rect.contains(*p)).map(rebase);
            let anchor = |p| {
                if rect.contains(p) {
                    return rebase(p);
                }
                let target = rebase(p);
                cells
                    .iter()
                    .min_by_key(|c| {
                        (
                            c.2.x.abs_diff(target.x) + c.2.y.abs_diff(target.y),
                            tile_order(side, c.2),
                        )
                    })
                    .map_or(first, |c| c.2)
            };
            province.centre = anchor(province.centre);
            province.seat = anchor(province.seat);
            cells.sort_unstable_by_key(|c| (c.0, c.1));
            for (chunk, start, _) in cells {
                if let Some(last) = province.runs.last_mut()
                    && last.chunk == chunk
                    && last.start + last.len == start
                {
                    last.len += 1;
                } else {
                    province.runs.push(ChunkRun {
                        chunk,
                        start,
                        len: 1,
                    });
                }
            }
            for run in &province.runs {
                chunks
                    .entry(run.chunk)
                    .or_default()
                    .push((provinces.len(), *run));
            }
            provinces.push(province);
        }
        for province in &mut provinces {
            province.neighbors.retain_mut(|neighbor| {
                let Some(&id) = ids.get(&neighbor.id) else {
                    return false;
                };
                neighbor.id = id;
                if let Some(c) = &mut neighbor.crossing {
                    if !rect.contains(c.from) || !rect.contains(c.to) {
                        return false;
                    }
                    c.from = rebase(c.from);
                    c.to = rebase(c.to);
                }
                true
            });
            province.neighbors.sort_by_key(|n| n.id);
        }
        for (chunk, runs) in chunks {
            let mut owners = [None; CHUNK_AREA as usize];
            for (index, run) in runs {
                owners[run.start as usize..(run.start + run.len) as usize].fill(Some(index));
            }
            let owner = |p: TileCoord| {
                owners[(p.y % CHUNK_TILES * CHUNK_TILES + p.x % CHUNK_TILES) as usize]
            };
            let scene = local.physical_chunk_with_cancel(
                chunk as i32 % across,
                chunk as i32 / across,
                cancelled,
            )?;
            for tile in scene.tiles {
                if let Some(i) = owner(tile.tile) {
                    provinces[i].terrain[tile.terrain.material.base() as usize] += 1;
                }
            }
            for resource in scene.resources {
                let node = resource.node;
                if let Some(i) = owner(node.tile) {
                    provinces[i].resources[node.kind as usize] += u64::from(node.initial_amount);
                }
            }
        }
        provinces.sort_by_key(|p| p.id);
        Ok(Self { side, provinces })
    }
}
