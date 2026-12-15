//! Allocate seats by area, then spread each region's share over its interior.
use super::{LandMasses, Rng, TileCoord};

pub(super) fn ideals(
    masses: &LandMasses,
    regions: &[Vec<TileCoord>],
    side: i32,
    count: usize,
    seed: Option<u64>,
) -> Option<Vec<TileCoord>> {
    let area: usize = regions.iter().map(Vec::len).sum();
    if area == 0 {
        return None;
    }
    // A small ring gives equal rival distances on a single continent.
    // The site search relocates obstructed anchors independently.
    if count <= 8 && regions.len() == 1 {
        return Some(super::match_ideals(side, count, seed));
    }
    // Reserve coverage when possible, then apportion the remaining seats
    // by Hamilton's method, breaking equal remainders by scan order.
    let reserve = usize::from(count >= regions.len());
    let remaining = count - reserve * regions.len();
    let mut order: Vec<_> = (0..regions.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(regions[i].len() * remaining % area));
    let mut quotas: Vec<_> = regions
        .iter()
        .map(|r| reserve + r.len() * remaining / area)
        .collect();
    for &i in order.iter().take(count - quotas.iter().sum::<usize>()) {
        quotas[i] += 1;
    }
    let mut rng = Rng::new(seed.unwrap_or(0));
    let mut starts = Vec::with_capacity(count);
    let step = masses.stride();
    for (region, quota) in regions.iter().zip(quotas) {
        if quota == 0 {
            continue;
        }
        // Prefer a complete ring of dry neighbours. Narrow regions still
        // participate when they have no interior big enough for their quota.
        let interior: Vec<_> = region
            .iter()
            .copied()
            .filter(|p| {
                // Leave room for the 65-tile starting kit at the map edges.
                let margin = 32.max(step);
                masses.inside_margin(*p, margin)
                    && [-step, 0, step].into_iter().all(|dx| {
                        [-step, 0, step]
                            .into_iter()
                            .all(|dy| masses.eligible(TileCoord::new(p.x + dx, p.y + dy)))
                    })
            })
            .collect();
        let mut region = if interior.len() >= quota {
            interior
        } else {
            region.clone()
        };
        for _ in 0..quota {
            // Best of 32 uniform samples. The exact separation check also
            // applies to every subsequent relocation by the site search.
            let index = (0..32).map(|_| rng.below(region.len())).max_by_key(|&i| {
                let p = region[i];
                starts
                    .iter()
                    .map(|q: &TileCoord| i64::from(p.x - q.x).pow(2) + i64::from(p.y - q.y).pow(2))
                    .min()
            })?;
            starts.push(region[index]);
            if region.len() > 1 {
                region.swap_remove(index);
            }
        }
    }
    for i in (1..starts.len()).rev() {
        starts.swap(i, rng.below(i + 1));
    }
    Some(starts)
}

/// The survey emits cell centres in row-major order. Keep that order for
/// membership checks even as the allocator shuffles its interior samples.
pub(super) struct Reservation<'a> {
    samples: &'a [TileCoord],
    stride: i32,
}

impl<'a> Reservation<'a> {
    pub(super) fn find(
        regions: &'a [Vec<TileCoord>],
        stride: i32,
        ideal: TileCoord,
    ) -> Option<Self> {
        // A single continent uses the canonical ring, possibly offshore.
        if regions.len() < 2 {
            return None;
        }
        regions
            .iter()
            .map(|samples| Self { samples, stride })
            .find(|r| r.contains(ideal))
    }

    pub(super) fn contains(&self, tile: TileCoord) -> bool {
        let cell = |v: i32| v.div_euclid(self.stride) * self.stride + self.stride / 2;
        self.samples
            .binary_search_by_key(&(cell(tile.y), cell(tile.x)), |p| (p.y, p.x))
            .is_ok()
    }

    /// Probe every cell before filling in gaps, so a distant clearing is
    /// cheap to find and a narrow one cannot be missed by a sparse walk.
    pub(super) fn sites(&self) -> impl Iterator<Item = TileCoord> + '_ {
        let step = self.stride;
        let offsets = -(step / 2)..step - step / 2;
        self.samples
            .iter()
            .copied()
            .chain(self.samples.iter().flat_map(move |p| {
                let cols = offsets.clone();
                offsets.clone().flat_map(move |dy| {
                    cols.clone()
                        .map(move |dx| TileCoord::new(p.x + dx, p.y + dy))
                })
            }))
    }
}

#[cfg(test)]
mod tests;
