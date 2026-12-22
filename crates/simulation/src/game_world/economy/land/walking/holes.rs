//! Close small enclosed gaps in the published territory raster.
use super::{CHUNK_TILES, page};
use aoe_core::{EntityId, TileCoord, TileRect};
use std::collections::BTreeMap;

pub(super) type Chunks = BTreeMap<TileCoord, [u32; 32]>;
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

pub(super) fn insert(chunks: &mut Chunks, tile: TileCoord) {
    chunks.entry(chunk(tile)).or_default()[row(tile)] |= bit(tile);
}

/// The tiles of `bounds` marked in `owned`, its raster row by row.
pub(super) fn insert_raster(chunks: &mut Chunks, bounds: TileRect, owned: &[bool]) {
    let width = bounds.width().max(1);
    for (y, cells) in (bounds.min.y..).zip(owned.chunks(width as usize)) {
        let mut x = 0;
        while x < width {
            let first = bounds.min.x + x;
            let end = width.min((first.div_euclid(CHUNK_TILES) + 1) * CHUNK_TILES - bounds.min.x);
            let bits = cells[x as usize..end as usize]
                .iter()
                .enumerate()
                .fold(0, |bits, (i, &on)| bits | (u32::from(on) << i))
                << first.rem_euclid(CHUNK_TILES);
            if bits != 0 {
                let tile = TileCoord::new(first, y);
                chunks.entry(chunk(tile)).or_default()[row(tile)] |= bits;
            }
            x = end;
        }
    }
}

/// A clearing is up to sixteen edge-connected, unclaimed tiles whose whole
/// boundary is this office. Seed from runs ending to its west. A ray which
/// cannot reach this office again within sixteen tiles leads outside or into
/// a gap already too large. Floods stop as soon as the rule is disproved.
pub(super) fn fill(
    chunks: &mut Chunks,
    unclaimed: impl Fn(TileCoord) -> bool,
    mut claim: impl FnMut(&[TileCoord]),
) {
    let mut seeds = Vec::new();
    for (&at, rows) in chunks.iter() {
        let east = chunks.get(&TileCoord::new(at.x + 1, at.y));
        for (y, &occupied) in rows.iter().enumerate() {
            let neighbor = (occupied >> 1) | east.map_or(0, |rows| rows[y] << 31);
            // A clearing of at most sixteen tiles must meet its east
            // boundary within this row and the next chunk's row. Check
            // the whole ray at once, before allocating a flood seed.
            let line = u64::from(occupied) | (u64::from(east.map_or(0, |rows| rows[y])) << 32);
            let mut edges = occupied & !neighbor;
            while edges != 0 {
                let x = at.x * CHUNK_TILES + edges.trailing_zeros() as i32 + 1;
                let ray = line >> (edges.trailing_zeros() + 2);
                if ray.trailing_zeros() < CLEARING_AREA as u32 {
                    seeds.push(TileCoord::new(x, at.y * CHUNK_TILES + y as i32));
                }
                edges &= edges - 1;
            }
        }
    }
    let mut rejected = Chunks::new();
    for seed in seeds {
        if contains(chunks, seed) || contains(&rejected, seed) {
            continue;
        }
        if !unclaimed(seed) {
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
                    .filter(|_| unclaimed(at) && !contains(&rejected, at))
                else {
                    for &seen in &tiles[..size] {
                        insert(&mut rejected, seen);
                    }
                    size = 0;
                    break 'component;
                };
                *slot = at;
                size += 1;
            }
        }
        for &tile in &tiles[..size] {
            insert(chunks, tile);
        }
        if size != 0 {
            claim(&tiles[..size]);
        }
    }
}

pub(super) fn claim<'a>(
    candidates: impl Iterator<Item = (EntityId, &'a [TileCoord])>,
    raw_owner: impl Fn(TileCoord) -> Option<EntityId>,
) -> BTreeMap<TileCoord, EntityId> {
    let mut owners = BTreeMap::new();
    for (office, clearing) in candidates {
        let mut available = [TileCoord::new(0, 0); CLEARING_AREA];
        let mut count = 0;
        for &tile in clearing {
            match raw_owner(tile) {
                None => {
                    available[count] = tile;
                    count += 1;
                }
                Some(id) if id != office => {
                    count = 0;
                    break;
                }
                Some(_) => {}
            }
        }
        for &tile in &available[..count] {
            owners.entry(tile).or_insert(office);
        }
    }
    owners
}
