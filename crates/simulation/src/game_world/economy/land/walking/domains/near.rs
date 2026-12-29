//! The sites within office reach, claimed by one flood from every seat at once.
//! It answers as one walking field per seat would: every step costs at least
//! five and moves one tile, so a walk within reach never leaves its seat's box.
use super::super::NEIGHBORS;
use super::super::ground::chunk_index;
use super::*;
use crate::game_world::economy::placement::perimeter;

const UNCLAIMED: Claim = (u32::MAX, EntityId(u32::MAX));

struct Page {
    steps: [Option<u8>; AREA],
    claims: [Claim; AREA],
}

/// Chunks are read as the flood reaches them.
struct Pages<'a, 'w> {
    ground: &'a Ground<'w>,
    size: (i32, i32),
    across: i32,
    pages: Vec<Option<Box<Page>>>,
}

impl Pages<'_, '_> {
    fn at(&mut self, tile: TileCoord) -> (&mut Page, usize) {
        let key = page(tile, CHUNK_TILES);
        let slot = (key.1 * self.across + key.0) as usize;
        let page = self.pages[slot].get_or_insert_with(|| {
            Box::new(Page {
                steps: self.ground.steps(key, self.size),
                claims: [UNCLAIMED; AREA],
            })
        });
        (page, chunk_index(tile))
    }

    fn inside(&self, tile: TileCoord) -> bool {
        tile.x >= 0 && tile.y >= 0 && tile.x < self.size.0 && tile.y < self.size.1
    }

    /// Whether the tile must be queued: a lower id at the same cost is
    /// already waiting in that cost's wave.
    fn lower(&mut self, tile: TileCoord, claim: Claim) -> bool {
        let (page, slot) = self.at(tile);
        let old = page.claims[slot];
        if claim >= old {
            return false;
        }
        page.claims[slot] = claim;
        claim.0 < old.0
    }
}

/// The lowest `(cost, seat)` of every target a seat reaches, and how many
/// tiles the flood expanded.
pub(super) fn claims(
    ground: &Ground<'_>,
    seats: &[(EntityId, TileRect)],
    targets: &BTreeSet<TileCoord>,
) -> (BTreeMap<TileCoord, Claim>, u64) {
    let world = ground.world;
    let size = (world.config.width_tiles, world.config.height_tiles);
    let across = (size.0 + CHUNK_TILES - 1) / CHUNK_TILES;
    let down = (size.1 + CHUNK_TILES - 1) / CHUNK_TILES;
    let mut pages = Pages {
        ground,
        size,
        across,
        pages: std::iter::repeat_with(|| None)
            .take((across * down) as usize)
            .collect(),
    };
    let reach = u32::from(field::REACH);
    let mut wave = vec![Vec::new(); usize::from(field::REACH) + 1];
    // A seat with no target in its box can claim none.
    let near: Vec<_> = seats
        .iter()
        .filter(|&&(_, origin)| {
            let bounds = Field::bounds(world, origin);
            let strip =
                TileCoord::new(bounds.min.x, i32::MIN)..TileCoord::new(bounds.max.x, i32::MIN);
            targets.range(strip).any(|&t| bounds.contains(t))
        })
        .collect();
    for &&(id, origin) in &near {
        for seed in perimeter(origin) {
            let cost = distance(field::center(origin), seed);
            if !pages.inside(seed) || cost > reach {
                continue;
            }
            let (page, slot) = pages.at(seed);
            if page.steps[slot].is_some() && pages.lower(seed, (cost, id)) {
                wave[cost as usize].push(seed);
            }
        }
    }
    let mut flooded = 0;
    for cost in 0..=reach {
        for from in std::mem::take(&mut wave[cost as usize]) {
            let (page, slot) = pages.at(from);
            let (best, id) = page.claims[slot];
            if best != cost {
                continue;
            }
            let mut mask = page.steps[slot].unwrap_or_default();
            flooded += 1;
            while mask != 0 {
                let (dx, dy) = NEIGHBORS[mask.trailing_zeros() as usize];
                mask &= mask - 1;
                let to = TileCoord::new(from.x + dx, from.y + dy);
                let step = if dx == 0 || dy == 0 {
                    field::ORTHOGONAL
                } else {
                    field::DIAGONAL
                };
                let next = cost + u32::from(step);
                if next <= reach && pages.inside(to) && pages.lower(to, (next, id)) {
                    wave[next as usize].push(to);
                }
            }
        }
    }
    let mut nearest = BTreeMap::new();
    for &tile in targets {
        if pages.inside(tile) {
            let (page, slot) = pages.at(tile);
            if page.claims[slot] != UNCLAIMED {
                nearest.insert(tile, page.claims[slot]);
            }
        }
    }
    // A seat's own footprint belongs to it, walked over or not.
    for &&(id, origin) in &near {
        for tile in field::tiles(origin).filter(|t| targets.contains(t)) {
            let claim = (distance(field::center(origin), tile), id);
            if claim.0 <= reach {
                let best = nearest.entry(tile).or_insert(claim);
                *best = (*best).min(claim);
            }
        }
    }
    (nearest, flooded)
}
