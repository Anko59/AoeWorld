//! Allocate seats by how much welcoming land each region has (by area where
//! the map cannot tell), then spread each region's share over its interior.
use super::{LandMasses, Rng, TileCoord};
use aoe_map::{EnvironmentPageError, MapChunkGenerator};

/// The welcome of every sample of `regions`, averaged over the cell and its
/// eight neighbours on eligible land; 0 where nobody can live. `None` when the
/// map has no vegetation source, or no welcoming land at all.
pub(super) fn welcome(
    generator: &MapChunkGenerator,
    masses: &LandMasses,
    regions: &[Vec<TileCoord>],
    cancelled: &dyn Fn() -> bool,
) -> Result<Option<Vec<Vec<u64>>>, EnvironmentPageError> {
    let mut own = std::collections::HashMap::new();
    for &tile in regions.iter().flatten() {
        let Some(welcome) = generator.welcome_at_with_cancel(tile, cancelled)? else {
            return Ok(None);
        };
        own.insert(tile, u64::from(welcome));
    }
    if own.values().all(|&welcome| welcome == 0) {
        return Ok(None);
    }
    let step = masses.stride();
    let mean = |tile: &TileCoord| {
        if own[tile] == 0 {
            return 0;
        }
        let around = [-step, 0, step].into_iter().flat_map(|dy| {
            [-step, 0, step].map(|dx| own.get(&TileCoord::new(tile.x + dx, tile.y + dy)))
        });
        let (sum, count) = around
            .flatten()
            .fold((0, 0), |(sum, count), welcome| (sum + welcome, count + 1));
        sum / count
    };
    Ok(Some(
        regions
            .iter()
            .map(|region| region.iter().map(mean).collect())
            .collect(),
    ))
}

/// A sample of a region and its weight in the draw.
type Site = (TileCoord, u64);

pub(super) fn ideals(
    masses: &LandMasses,
    regions: &[Vec<TileCoord>],
    welcome: Option<&[Vec<u64>]>,
    side: i32,
    count: usize,
    seed: Option<u64>,
) -> Option<Vec<TileCoord>> {
    if regions.iter().all(Vec::is_empty) {
        return None;
    }
    // A small ring gives equal rival distances on a single continent.
    // The site search relocates obstructed anchors independently.
    if count <= 8 && regions.len() == 1 {
        return Some(super::match_ideals(side, count, seed));
    }
    let mut regions: Vec<Vec<Site>> = match welcome {
        None => regions
            .iter()
            .map(|region| region.iter().map(|&tile| (tile, 1)).collect())
            .collect(),
        Some(welcome) => regions
            .iter()
            .zip(welcome)
            .map(|(region, welcome)| {
                let sites = region.iter().copied().zip(welcome.iter().copied());
                sites.filter(|(_, weight)| *weight > 0).collect()
            })
            .collect(),
    };
    let sum = |region: &[Site]| {
        region
            .iter()
            .map(|(_, weight)| *weight as usize)
            .sum::<usize>()
    };
    let mut weights: Vec<usize> = regions.iter().map(|region| sum(region)).collect();
    if welcome.is_some() {
        // Land worth less than half a seat stays empty, unless every land is:
        // then the most welcoming ones share the seats.
        let all: usize = weights.iter().sum();
        let worth = |weight: usize| weight * count * 2 >= all;
        let any = weights.iter().any(|&weight| worth(weight));
        let kept = |weight: usize| if any { worth(weight) } else { weight > 0 };
        regions.retain(|region| kept(sum(region)));
        weights.retain(|&weight| kept(weight));
    }
    let area: usize = weights.iter().sum();
    // Reserve coverage when possible, then apportion the remaining seats
    // by Hamilton's method, breaking equal remainders by scan order.
    let reserve = usize::from(count >= regions.len());
    let remaining = count - reserve * regions.len();
    let mut order: Vec<_> = (0..regions.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(weights[i] * remaining % area));
    let mut quotas: Vec<_> = weights
        .iter()
        .map(|weight| reserve + weight * remaining / area)
        .collect();
    for &i in order.iter().take(count - quotas.iter().sum::<usize>()) {
        quotas[i] += 1;
    }
    let mut rng = Rng::new(seed.unwrap_or(0));
    let mut starts: Vec<TileCoord> = Vec::with_capacity(count);
    let step = masses.stride();
    // Welcome counts only between places this far from every rival.
    let spacing = i64::from(side / (3 * (count as f64).sqrt().ceil() as i32)).pow(2);
    for (region, quota) in regions.iter().zip(quotas) {
        if quota == 0 {
            continue;
        }
        // Prefer a complete ring of dry neighbours. Narrow regions still
        // participate when they have no interior big enough for their quota.
        let interior: Vec<_> = region
            .iter()
            .copied()
            .filter(|(p, _)| {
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
            // Best of 32 samples, drawn by weight. The exact separation check
            // also applies to every subsequent relocation by the site search.
            let mut total = 0;
            let ends: Vec<_> = region
                .iter()
                .map(|(_, weight)| {
                    total += *weight as usize;
                    total
                })
                .collect();
            let draw = |_| {
                let at = rng.below(total);
                ends.partition_point(|&end| end <= at)
            };
            let index = (0..32).map(draw).max_by_key(|&i| {
                let (p, weight) = region[i];
                let nearest = starts
                    .iter()
                    .map(|q| i64::from(p.x - q.x).pow(2) + i64::from(p.y - q.y).pow(2))
                    .min()
                    .unwrap_or(1 << 40);
                if nearest < spacing {
                    nearest
                } else {
                    nearest * weight as i64
                }
            })?;
            starts.push(region[index].0);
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

    /// Probe every cell, the nearest to `ideal` first, before filling in gaps,
    /// so a distant clearing is cheap to find and a narrow one cannot be missed
    /// by a sparse walk.
    pub(super) fn sites(&self, ideal: TileCoord) -> impl Iterator<Item = TileCoord> + use<> {
        let step = self.stride;
        let offsets = -(step / 2)..step - step / 2;
        let mut cells = self.samples.to_vec();
        cells.sort_by_key(|p| {
            let (dx, dy) = (i64::from(p.x - ideal.x), i64::from(p.y - ideal.y));
            dx * dx + dy * dy
        });
        cells
            .clone()
            .into_iter()
            .chain(cells.into_iter().flat_map(move |p| {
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
