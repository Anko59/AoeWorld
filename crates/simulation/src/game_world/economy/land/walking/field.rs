//! A bounded, exact weighted field over the shared region terrain.
use super::{NEIGHBORS, ground::chunk_index, neighbors, pages};
use crate::{GameWorld, Terrain};
use aoe_core::{PlayerId, TileCoord, TileRect};
use aoe_map::{CHUNK_TILES, MapRegionGround};

mod masks;
use masks::Masks;
#[path = "repair.rs"]
mod repair;

const RADIUS: i32 = super::super::super::steward::STEWARD_RULES.radius_tiles;
const ORTHOGONAL: u16 = 5;
const DIAGONAL: u16 = 7;
pub(super) const REACH: u16 = RADIUS as u16 * ORTHOGONAL;

#[derive(Debug, Eq, PartialEq)]
pub(super) struct TerrainKey {
    pub(super) origin: TileRect,
    pub(super) bounds: TileRect,
    bridges: u64,
    barriers: Box<[u64]>,
}

impl TerrainKey {
    pub(super) fn new(
        world: &GameWorld,
        player: PlayerId,
        origin: TileRect,
        bounds: TileRect,
    ) -> Self {
        let start = TileCoord::new(bounds.min.x, i32::MIN);
        let end = TileCoord::new(bounds.max.x, i32::MIN);
        let barriers = world
            .economy
            .walking
            .walls
            .range(start..end)
            .filter(|&&tile| bounds.contains(tile))
            .copied()
            .chain(
                world
                    .economy
                    .gate_tiles
                    .range(start..end)
                    .filter_map(|(&tile, _)| {
                        (bounds.contains(tile) && !world.gate_admits_owner(player, tile))
                            .then_some(tile)
                    }),
            );
        Self {
            origin,
            bounds,
            bridges: world.economy.walking.bridge_revision(bounds),
            barriers: Box::default(),
        }
        .with_barriers(barriers)
    }

    /// A domain grows only over ground its owner has explored: unexplored
    /// tiles are barriers, never part of the walking zone.
    pub(super) fn within_explored(mut self, world: &GameWorld, player: PlayerId) -> Self {
        let origin = self.origin;
        world.for_each_unexplored(player, self.bounds, |tile| {
            if !origin.contains(tile) {
                self.insert_barrier(tile);
            }
        });
        self
    }

    /// More tiles no unit may stand on, e.g. buildings for a route guide.
    pub(super) fn with_barriers(mut self, extra: impl IntoIterator<Item = TileCoord>) -> Self {
        for tile in extra {
            self.insert_barrier(tile);
        }
        self
    }

    fn insert_barrier(&mut self, tile: TileCoord) {
        let bounds = self.bounds;
        debug_assert!(bounds.contains(tile));
        let word_bits = u64::BITS as usize;
        if self.barriers.is_empty() {
            let cells = (bounds.width() * bounds.height()) as usize;
            self.barriers = vec![0; cells.div_ceil(word_bits)].into_boxed_slice();
        }
        let slot = local_index(bounds, tile);
        self.barriers[slot / word_bits] |= 1 << (slot % word_bits);
    }

    fn is_barrier(&self, tile: TileCoord) -> bool {
        let slot = local_index(self.bounds, tile);
        self.barriers
            .get(slot / u64::BITS as usize)
            .is_some_and(|word| word >> (slot % u64::BITS as usize) & 1 == 1)
    }

    pub(super) fn same_bridges(&self, other: &Self) -> bool {
        self.bridges == other.bridges
    }

    /// The slots whose barrier differs from `old`'s over the same box.
    pub(super) fn changed_slots(&self, old: &Self) -> Vec<usize> {
        let words = self.barriers.len().max(old.barriers.len());
        let word = |key: &Self, index: usize| key.barriers.get(index).copied().unwrap_or(0);
        (0..words)
            .flat_map(|index| {
                let mut diff = word(self, index) ^ word(old, index);
                std::iter::from_fn(move || {
                    (diff != 0).then(|| {
                        let bit = diff.trailing_zeros() as usize;
                        diff &= diff - 1;
                        index * u64::BITS as usize + bit
                    })
                })
            })
            .collect()
    }

    fn barrier_slots(&self) -> impl Iterator<Item = usize> {
        self.barriers.iter().enumerate().flat_map(|(index, &word)| {
            let mut word = word;
            std::iter::from_fn(move || {
                if word == 0 {
                    return None;
                }
                let bit = word.trailing_zeros() as usize;
                word &= word - 1;
                Some(index * u64::BITS as usize + bit)
            })
        })
    }
}

#[derive(Debug)]
pub(super) struct Field {
    pub(super) terrain: TerrainKey,
    center: TileCoord,
    // Uniform terrain without barriers needs neither raster.
    ground: Option<Masks>,
    costs: Option<Vec<u16>>,
}

impl Field {
    pub(super) fn bounds(world: &GameWorld, origin: TileRect) -> TileRect {
        let center = center(origin);
        TileRect::new(
            TileCoord::new((center.x - RADIUS).max(0), (center.y - RADIUS).max(0)),
            TileCoord::new(
                (center.x + RADIUS + 1).min(world.config.width_tiles),
                (center.y + RADIUS + 1).min(world.config.height_tiles),
            ),
        )
    }

    pub(super) fn new(world: &GameWorld, terrain: TerrainKey) -> Option<Self> {
        Self::build(world, terrain, None)
    }

    /// A finished guide only answers cost queries. It never needs the
    /// movement masks or barriers used for a later office repair.
    pub(super) fn into_guide(mut self) -> super::RouteGuide {
        self.ground = None;
        self.terrain.barriers = Box::default();
        super::RouteGuide(self)
    }

    /// The field for `terrain`, repaired from `old` over the same box where
    /// only a few edges changed (a wall, a gate, a bridge): the same costs as
    /// [`Field::new`], without walking the whole box again.
    pub(super) fn repaired(world: &GameWorld, terrain: TerrainKey, old: &Self) -> Option<Self> {
        Self::build(world, terrain, Some(old))
    }

    fn build(world: &GameWorld, terrain: TerrainKey, old: Option<&Self>) -> Option<Self> {
        let terrain = match old {
            Some(old) => match Self::patched(world, terrain, old) {
                Ok(field) => return field,
                Err(terrain) => terrain,
            },
            None => terrain,
        };
        let bounds = terrain.bounds;
        let mut field = Self {
            center: center(terrain.origin),
            terrain,
            ground: None,
            costs: None,
        };
        let area = (bounds.width() * bounds.height()) as usize;
        let mut ground;
        let overlay = match &world.terrain {
            Terrain::Uniform(_) if field.terrain.barriers.is_empty() => return Some(field),
            Terrain::Uniform(_) => {
                ground = vec![Some(u8::MAX); area];
                None
            }
            Terrain::Map { generator, overlay } => {
                ground = vec![None; area];
                let region = MapRegionGround::new(generator, overlay, &|| false);
                let size = (world.config.width_tiles, world.config.height_tiles);
                for (x, y) in pages(bounds, CHUNK_TILES) {
                    let chunk = world.economy.walking.ground_chunk(&region, (x, y), size);
                    let covered = TileRect::new(
                        TileCoord::new(
                            bounds.min.x.max(x * CHUNK_TILES),
                            bounds.min.y.max(y * CHUNK_TILES),
                        ),
                        TileCoord::new(
                            bounds.max.x.min((x + 1) * CHUNK_TILES),
                            bounds.max.y.min((y + 1) * CHUNK_TILES),
                        ),
                    );
                    for y in covered.min.y..covered.max.y {
                        let tile = TileCoord::new(covered.min.x, y);
                        let to = field.index(tile);
                        let from = chunk_index(tile);
                        let count = covered.width() as usize;
                        ground[to..to + count].copy_from_slice(&chunk[from..from + count]);
                    }
                }
                if region.error().is_some() {
                    return None;
                }
                Some(overlay)
            }
        };
        field.clip(&mut ground, overlay);
        let ground = Masks::pack(ground);
        let previous = old.filter(|old| {
            old.terrain.origin == field.terrain.origin && old.terrain.bounds == bounds
        });
        field.costs = Some(
            previous
                .and_then(|old| {
                    field.repair_costs(old.ground.as_ref()?, old.costs.as_ref()?, &ground)
                })
                .unwrap_or_else(|| field.walk_costs(&ground)),
        );
        field.ground = Some(ground);
        Some(field)
    }

    fn clip(&self, ground: &mut [Option<u8>], overlay: Option<&aoe_map::ResourceOverlay>) {
        let bounds = self.terrain.bounds;
        let width = bounds.width() as usize;
        let height = bounds.height() as usize;
        let strip = |cell: &mut Option<u8>, bits: u8| {
            if let Some(mask) = cell {
                *mask &= !bits;
            }
        };
        for row in ground.chunks_exact_mut(width) {
            strip(&mut row[0], 0b0010_1001);
            strip(&mut row[width - 1], 0b1001_0100);
        }
        for x in 0..width {
            strip(&mut ground[x], 0b0000_0111);
            strip(&mut ground[(height - 1) * width + x], 0b1110_0000);
        }
        for slot in self.terrain.barrier_slots() {
            let tile = self.tile(slot);
            ground[slot] = None;
            // A barrier's ground is cleared outright: only open neighbours
            // need their steps into it removed. An unexplored expanse used
            // to visit every interior tile's neighbours (asia-10: 142M bridge
            // reads in 865 field builds).
            for from in neighbors(tile)
                .filter(|&from| bounds.contains(from) && !self.terrain.is_barrier(from))
            {
                let bits = barrier_bits(from, tile, overlay);
                strip(&mut ground[self.index(from)], bits);
            }
        }
    }

    fn walk_costs(&self, ground: &Masks) -> Vec<u16> {
        let mut costs = vec![u16::MAX; ground.steps.len()];
        let mut wave = vec![Vec::new(); usize::from(REACH) + 1];
        let bounds = self.terrain.bounds;
        let origin = self.terrain.origin;
        for seed in super::super::super::placement::perimeter(origin) {
            if bounds.contains(seed) && ground.get(self.index(seed)).is_some() {
                let cost = self.straight_cost(seed);
                let slot = self.index(seed);
                costs[slot] = cost;
                wave[usize::from(cost)].push(slot);
            }
        }
        // Belongs to the office even though paths start at actual exits.
        for tile in tiles(origin).filter(|&tile| bounds.contains(tile)) {
            costs[self.index(tile)] = self.straight_cost(tile);
        }
        self.relax(ground, &mut costs, wave);
        costs
    }

    /// Each direction's slot offset and step cost.
    fn steps(&self) -> [(i32, u16); 8] {
        let width = self.terrain.bounds.width();
        NEIGHBORS.map(|(dx, dy)| {
            let step = if dx == 0 || dy == 0 {
                ORTHOGONAL
            } else {
                DIAGONAL
            };
            (dy * width + dx, step)
        })
    }

    /// Spreads the costs queued in `wave` (one list per cost) over `ground`.
    fn relax(&self, ground: &Masks, costs: &mut [u16], mut wave: Vec<Vec<usize>>) {
        let steps = self.steps();
        for distance in 0..=REACH {
            for from in std::mem::take(&mut wave[usize::from(distance)]) {
                if costs[from] != distance {
                    continue;
                }
                let mut mask = ground.steps[from];
                while mask != 0 {
                    let bit = mask.trailing_zeros() as usize;
                    mask &= mask - 1;
                    let (offset, step) = steps[bit];
                    let next = distance + step;
                    let to = (from as i32 + offset) as usize;
                    if next <= REACH && next < costs[to] {
                        costs[to] = next;
                        wave[usize::from(next)].push(to);
                    }
                }
            }
        }
    }

    fn straight_cost(&self, tile: TileCoord) -> u16 {
        let dx = tile.x.abs_diff(self.center.x);
        let dy = tile.y.abs_diff(self.center.y);
        (dx.abs_diff(dy) * u32::from(ORTHOGONAL) + dx.min(dy) * u32::from(DIAGONAL)) as u16
    }

    fn tile(&self, slot: usize) -> TileCoord {
        let bounds = self.terrain.bounds;
        let width = bounds.width() as usize;
        TileCoord::new(
            bounds.min.x + (slot % width) as i32,
            bounds.min.y + (slot / width) as i32,
        )
    }

    fn index(&self, tile: TileCoord) -> usize {
        local_index(self.terrain.bounds, tile)
    }

    /// Costs before the reach cutoff. Map fields already have a row-major
    /// grid. Only unblocked uniform terrain needs a temporary one.
    pub(super) fn raster(&self) -> std::borrow::Cow<'_, [u16]> {
        match &self.costs {
            Some(costs) => std::borrow::Cow::Borrowed(costs),
            None => std::borrow::Cow::Owned(
                tiles(self.terrain.bounds)
                    .map(|tile| self.straight_cost(tile))
                    .collect(),
            ),
        }
    }

    pub(super) fn cost(&self, tile: TileCoord) -> Option<u16> {
        if !self.terrain.bounds.contains(tile) {
            return None;
        }
        let cost = self
            .costs
            .as_ref()
            .map_or_else(|| self.straight_cost(tile), |costs| costs[self.index(tile)]);
        (cost <= REACH).then_some(cost)
    }

    /// The tiles, one tile wider, whose reach cost or ground step differs
    /// from `old`'s over the same box (`Some(None)`: none), or `None` when
    /// the two fields cover different boxes.
    pub(super) fn changed_tiles(&self, old: &Self) -> Option<Option<TileRect>> {
        if self.terrain.bounds != old.terrain.bounds
            || self.center != old.center
            || self.ground.is_some() != old.ground.is_some()
        {
            return None;
        }
        let reach = |field: &Self, slot: usize| {
            let cost = field.costs.as_ref().map_or_else(
                || field.straight_cost(field.tile(slot)),
                |costs| costs[slot],
            );
            (cost <= REACH).then_some(cost)
        };
        let step = |field: &Self, slot: usize| field.ground.as_ref().map(|ground| ground.get(slot));
        let width = self.terrain.bounds.width() as usize;
        let slots = width * self.terrain.bounds.height() as usize;
        let mut span: Option<(usize, usize, usize, usize)> = None;
        for slot in
            (0..slots).filter(|&s| reach(self, s) != reach(old, s) || step(self, s) != step(old, s))
        {
            let (x, y) = (slot % width, slot / width);
            span = Some(span.map_or((x, y, x, y), |(lx, ly, hx, hy)| {
                (lx.min(x), ly.min(y), hx.max(x), hy.max(y))
            }));
        }
        let min = self.terrain.bounds.min;
        Some(span.map(|(lx, ly, hx, hy)| {
            TileRect::new(
                TileCoord::new(min.x + lx as i32 - 1, min.y + ly as i32 - 1),
                TileCoord::new(min.x + hx as i32 + 2, min.y + hy as i32 + 2),
            )
        }))
    }

    /// Heap bytes of the ground and cost grids this field holds.
    pub(super) fn grid_bytes(&self) -> usize {
        let barriers = std::mem::size_of_val(&*self.terrain.barriers);
        barriers
            + self.ground.as_ref().map_or(0, Masks::storage_bytes)
            + self
                .costs
                .as_ref()
                .map_or(0, |c| c.len() * size_of::<u16>())
    }

    pub(super) fn approach_cost(&self, tile: TileCoord) -> Option<u16> {
        self.cost(tile)
            .or_else(|| neighbors(tile).filter_map(|t| self.cost(t)).min())
    }

    /// Region labels of the tiles `owned` (row by row over the box).
    pub(super) fn regions(&self, owned: impl FnOnce() -> Vec<bool>) -> Option<Vec<u32>> {
        let ground = self.ground.as_ref()?;
        let steps = owned()
            .into_iter()
            .enumerate()
            .map(|(slot, mine)| if mine { ground.get(slot) } else { None })
            .collect::<Vec<_>>();
        Some(aoe_map::clipped_region_labels(
            self.terrain.bounds.width() as usize,
            &steps,
        ))
    }
}

/// The steps of `from` into barrier `tile`, and the diagonals cutting its
/// corner unless a bridge carries them.
fn barrier_bits(
    from: TileCoord,
    tile: TileCoord,
    overlay: Option<&aoe_map::ResourceOverlay>,
) -> u8 {
    let mut bits = 0;
    for (bit, (dx, dy)) in NEIGHBORS.into_iter().enumerate() {
        let to = TileCoord::new(from.x + dx, from.y + dy);
        let corner = dx != 0
            && dy != 0
            && (tile == TileCoord::new(from.x, to.y) || tile == TileCoord::new(to.x, from.y));
        if to == tile || (corner && !overlay.is_some_and(|o| o.bridge_edge(from, to) == Some(true)))
        {
            bits |= 1 << bit;
        }
    }
    bits
}

pub(super) fn tiles(rect: TileRect) -> impl Iterator<Item = TileCoord> {
    (rect.min.y..rect.max.y)
        .flat_map(move |y| (rect.min.x..rect.max.x).map(move |x| TileCoord::new(x, y)))
}

fn local_index(bounds: TileRect, tile: TileCoord) -> usize {
    ((tile.y - bounds.min.y) * bounds.width() + tile.x - bounds.min.x) as usize
}

fn center(origin: TileRect) -> TileCoord {
    TileCoord::new(
        (origin.min.x + origin.max.x) / 2,
        (origin.min.y + origin.max.y) / 2,
    )
}

#[cfg(test)]
mod tests;
