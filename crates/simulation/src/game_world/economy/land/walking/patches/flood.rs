//! Expand a horizontal run at a time. Every eight-connected neighbour
//! is either in the run, one of the two padded strips above and below,
//! or across a chunk edge. Defer those crossings to the catalog.
use super::super::ground::chunk_index;
use super::{Block, CHUNK_TILES, ResourceKind, TileCoord};

struct Run {
    left: i32,
    right: i32,
    y: i32,
}

impl Block {
    fn unclaimed(&self, at: usize, kind: ResourceKind) -> bool {
        self.patch[at] == u32::MAX && self.kinds[at] == Some(kind)
    }

    fn take_run(
        &mut self,
        seed: TileCoord,
        kind: ResourceKind,
        patch: u32,
        tiles: &mut Vec<TileCoord>,
        width: i32,
    ) -> Run {
        let at = chunk_index(seed);
        let mut first = at;
        let mut last = at;
        let row = at / CHUNK_TILES as usize * CHUNK_TILES as usize;
        while first > row && self.unclaimed(first - 1, kind) {
            first -= 1;
        }
        let end = (row + CHUNK_TILES as usize).min(at + (width - seed.x) as usize);
        while last + 1 < end && self.unclaimed(last + 1, kind) {
            last += 1;
        }
        self.patch[first..=last].fill(patch);
        let left = seed.x - (at - first) as i32;
        let right = seed.x + (last - at) as i32;
        tiles.extend((left..=right).map(|x| TileCoord::new(x, seed.y)));
        Run {
            left,
            right,
            y: seed.y,
        }
    }

    pub(super) fn flood(
        &mut self,
        seed: TileCoord,
        kind: ResourceKind,
        patch: u32,
        size: (i32, i32),
        tiles: &mut Vec<TileCoord>,
        seams: &mut Vec<TileCoord>,
    ) {
        let x0 = seed.x.div_euclid(CHUNK_TILES) * CHUNK_TILES;
        let y0 = seed.y.div_euclid(CHUNK_TILES) * CHUNK_TILES;
        let x1 = x0 + CHUNK_TILES;
        let y1 = y0 + CHUNK_TILES;
        let first = self.take_run(seed, kind, patch, tiles, size.0);
        let mut work = Vec::new();
        let mut current = Some(first);
        while let Some(Run { left, right, y }) = current {
            let start = (left - 1).max(0);
            let end = (right + 1).min(size.0 - 1);
            if start < x0 {
                seams.push(TileCoord::new(start, y));
            }
            if end >= x1 {
                seams.push(TileCoord::new(end, y));
            }
            for row in [y - 1, y + 1] {
                if row < 0 || row >= size.1 {
                    continue;
                }
                if row < y0 || row >= y1 {
                    seams.extend((start..=end).map(|x| TileCoord::new(x, row)));
                    continue;
                }
                if start < x0 {
                    seams.push(TileCoord::new(start, row));
                }
                if end >= x1 {
                    seams.push(TileCoord::new(end, row));
                }
                let mut x = start.max(x0);
                while x <= end.min(x1 - 1) {
                    let tile = TileCoord::new(x, row);
                    if self.unclaimed(chunk_index(tile), kind) {
                        let run = self.take_run(tile, kind, patch, tiles, size.0);
                        x = run.right + 1;
                        work.push(run);
                    } else {
                        x += 1;
                    }
                }
            }
            current = work.pop();
        }
    }
}
