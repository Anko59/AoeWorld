//! Close small enclosed gaps in the published territory raster.
use super::{CHUNK_TILES, page};
use aoe_core::TileCoord;
use std::collections::{BTreeMap, BTreeSet};

type Chunks = BTreeMap<TileCoord, [u32; 32]>;
const CLEARING_AREA: usize = 16;

fn chunk(tile: TileCoord) -> TileCoord {
    let (x, y) = page(tile, CHUNK_TILES);
    TileCoord::new(x, y)
}

fn row(tile: TileCoord) -> usize {
    tile.y.rem_euclid(CHUNK_TILES) as usize
}

fn bit(tile: TileCoord) -> u32 {
    1 << tile.x.rem_euclid(CHUNK_TILES)
}

fn contains(chunks: &Chunks, tile: TileCoord) -> bool {
    chunks
        .get(&chunk(tile))
        .is_some_and(|rows| rows[row(tile)] & bit(tile) != 0)
}

/// A clearing is up to sixteen edge-connected, unclaimed tiles whose whole
/// boundary is this office. Seed from runs ending to its west. A ray which
/// cannot reach this office again within sixteen tiles leads outside or into
/// a gap already too large. Floods stop as soon as the rule is disproved.
pub(super) fn fill(chunks: &mut Chunks, unclaimed: impl Fn(TileCoord) -> bool) {
    let mut seeds = Vec::new();
    for (&at, rows) in chunks.iter() {
        let east = chunks.get(&TileCoord::new(at.x + 1, at.y));
        for (y, &occupied) in rows.iter().enumerate() {
            let neighbor = (occupied >> 1) | east.map_or(0, |rows| rows[y] << 31);
            let mut edges = occupied & !neighbor;
            while edges != 0 {
                let x = at.x * CHUNK_TILES + edges.trailing_zeros() as i32 + 1;
                seeds.push(TileCoord::new(x, at.y * CHUNK_TILES + y as i32));
                edges &= edges - 1;
            }
        }
    }
    let mut rejected = BTreeSet::new();
    for seed in seeds {
        if contains(chunks, seed) || rejected.contains(&seed) {
            continue;
        }
        let bounded = (1..=CLEARING_AREA as i32)
            .any(|dx| contains(chunks, TileCoord::new(seed.x + dx, seed.y)));
        if !bounded || !unclaimed(seed) {
            continue;
        }
        let mut tiles = [seed; CLEARING_AREA];
        let mut size = 1;
        let mut next = 0;
        'component: while let Some(&tile) = tiles[..size].get(next) {
            next += 1;
            for (dx, dy) in [(-1, 0), (0, -1), (1, 0), (0, 1)] {
                let at = TileCoord::new(tile.x + dx, tile.y + dy);
                if contains(chunks, at) || tiles[..size].contains(&at) {
                    continue;
                }
                let Some(slot) = tiles
                    .get_mut(size)
                    .filter(|_| unclaimed(at) && !rejected.contains(&at))
                else {
                    rejected.extend(tiles[..size].iter().copied());
                    size = 0;
                    break 'component;
                };
                *slot = at;
                size += 1;
            }
        }
        for &tile in &tiles[..size] {
            chunks.entry(chunk(tile)).or_default()[row(tile)] |= bit(tile);
        }
    }
}
