//! Allocate seats by area, then spread each region's share over its interior.
use super::{LandMasses, Rng, TileCoord};

pub(super) fn ideals(
    masses: &LandMasses,
    side: i32,
    count: usize,
    seed: Option<u64>,
) -> Option<Vec<TileCoord>> {
    let regions = masses.regions();
    let area: usize = regions.iter().map(Vec::len).sum();
    if area == 0 {
        return None;
    }
    // A small ring gives equal rival distances on a single continent.
    // Use it only if every anchor already lies on eligible land.
    if count <= 8 && regions.len() == 1 {
        let ring = super::match_ideals(side, count, seed);
        if ring.iter().all(|&tile| masses.eligible(tile)) {
            return Some(ring);
        }
    }
    // Hamilton apportionment, breaking equal remainders by scan order.
    let mut order: Vec<_> = (0..regions.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(regions[i].len() * count % area));
    let mut quotas: Vec<_> = regions.iter().map(|r| r.len() * count / area).collect();
    for &i in order.iter().take(count - quotas.iter().sum::<usize>()) {
        quotas[i] += 1;
    }
    let mut rng = Rng::new(seed.unwrap_or(0));
    let mut starts = Vec::with_capacity(count);
    let step = masses.stride();
    for (mut region, quota) in regions.into_iter().zip(quotas) {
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
        if interior.len() >= quota {
            region = interior;
        }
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

#[cfg(test)]
mod tests;
