//! Compute the office's raw ownership in row order, before clearing fills.
use super::{LOCALITY, Walking, field::REACH, pages};
use aoe_core::TileRect;
use std::ops::Range;

impl Walking {
    pub(super) fn owned(&self, index: usize) -> Vec<bool> {
        let id = self.sources[index].0;
        let field = &self.fields[index].active.field;
        let bounds = field.terrain.bounds;
        let mine = field.raster();
        let mut owned: Vec<_> = mine.iter().map(|&cost| cost <= REACH).collect();

        // A rival with a cost on any tile of this box is on that tile's
        // page. Look it up once, then compare only the overlapping rows.
        let mut rivals = pages(bounds, LOCALITY)
            .flat_map(|cell| self.nearby.get(&cell).into_iter().flatten().copied())
            .filter(|&i| i != index)
            .collect::<Vec<_>>();
        rivals.sort_unstable();
        rivals.dedup();
        for i in rivals {
            let other = &self.fields[i].active.field;
            let Some(rows) = overlap(bounds, other.terrain.bounds) else {
                continue;
            };
            let wins_ties = id < self.sources[i].0;
            let theirs = other.raster();
            // A rival beyond reach loses to every reachable tile of ours.
            // Ours started false beyond reach, and comparisons only clear it.
            for (here, there) in rows {
                let costs = mine[here.clone()].iter().zip(&theirs[there]);
                for (keep, (&a, &b)) in owned[here].iter_mut().zip(costs) {
                    *keep &= (a < b) | (wins_ties & (a == b));
                }
            }
        }

        // A patch overrides even an unreachable or cheaper rival tile.
        // Each populated block is read once, including partial edge blocks.
        for (area, block) in self.patch_owners.blocks(bounds) {
            for (here, there) in overlap(bounds, area).into_iter().flatten() {
                for (keep, &owner) in owned[here].iter_mut().zip(&block[there]) {
                    if let Some(owner) = owner {
                        *keep = owner == id;
                    }
                }
            }
        }
        owned
    }
}

/// Matching row spans of two row-major rasters, clipped to their intersection.
fn overlap(a: TileRect, b: TileRect) -> Option<impl Iterator<Item = (Range<usize>, Range<usize>)>> {
    let x = a.min.x.max(b.min.x);
    let y = a.min.y.max(b.min.y);
    let end = a.max.y.min(b.max.y);
    let len = a.max.x.min(b.max.x) - x;
    if len <= 0 || y >= end {
        return None;
    }
    let row = move |r: TileRect, y: i32| {
        let start = ((y - r.min.y) * r.width() + x - r.min.x) as usize;
        start..start + len as usize
    };
    Some((y..end).map(move |y| (row(a, y), row(b, y))))
}
