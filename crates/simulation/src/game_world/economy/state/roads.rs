//! Finished road tiles, and the network they make for route choice.
//!
//! Tiles are grouped in small cells. The connected road tiles of one cell
//! are a patch, reached through one of its tiles; patches of neighbouring
//! cells that touch are linked at the length of the road between those
//! tiles, over the two patches alone. Patches are worked out when a route first asks and dropped when a
//! tile near them changes. They depend on the road tiles alone, so no route
//! depends on who asked first.
use super::blocked::BlockedTiles;
use crate::game_world::visibility::TileHasher;
use aoe_core::TileCoord;
use aoe_map::straight_cost;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap};
use std::hash::BuildHasherDefault;
use std::sync::OnceLock;

#[path = "roads/networks.rs"]
mod networks;
#[path = "roads/tests.rs"]
#[cfg(test)]
mod tests;

/// Side of a cell, in tiles.
pub(crate) const CELL: i32 = 8;
/// Side of an area `areas` counts road tiles in: a whole number of cells.
const AREA: i32 = 4 * CELL;
const SIDE: i32 = AREA / CELL;

/// A patch: its cell, and its place among the patches of that cell.
pub(crate) type PatchKey = (TileCoord, u8);

/// The connected road tiles of one cell.
#[derive(Debug)]
pub(crate) struct Patch {
    /// The tile the patch is measured from.
    pub(crate) at: TileCoord,
    pub(crate) tiles: Vec<TileCoord>,
    /// Neighbouring patches and the length of the road to their tile.
    pub(crate) links: Vec<(PatchKey, u32)>,
}

#[derive(Debug, Default)]
pub(crate) struct Roads {
    tiles: BlockedTiles,
    /// One bit per occupied cell, in row order within the area.
    areas: BTreeMap<TileCoord, u16>,
    cells: HashMap<TileCoord, RoadCell, BuildHasherDefault<TileHasher>>,
    networks: aoe_map::FastMap<TileCoord, Network>,
}

/// A road can run through any number of neighbouring occupied cells, but
/// never farther. Include diagonals and even cells whose tiles do not touch.
/// This overestimate stays valid until a cell fills or empties.
#[derive(Debug)]
pub(crate) struct Network {
    min: TileCoord,
    max: TileCoord,
    /// Least cell in coordinate order, independent of the order of edits.
    pub(crate) first: TileCoord,
    pub(crate) cells: Vec<TileCoord>,
}

impl Network {
    /// Least possible distance off the road at one end of the journey.
    pub(crate) fn distance(&self, tile: TileCoord) -> u64 {
        let nearest = TileCoord::new(
            tile.x.clamp(self.min.x, self.max.x),
            tile.y.clamp(self.min.y, self.max.y),
        );
        straight_cost(tile, nearest)
    }
}

/// Edits have exclusive access. Between them every worker can borrow the
/// same patch slice without locking a map or counting references.
#[derive(Debug, Default)]
struct RoadCell {
    count: u8,
    network: TileCoord,
    patches: OnceLock<Vec<Patch>>,
}

fn cell_bit(cell: TileCoord) -> u16 {
    const _: () = assert!(SIDE * SIDE == u16::BITS as i32);
    1 << (cell.y.rem_euclid(SIDE) * SIDE + cell.x.rem_euclid(SIDE))
}

pub(crate) fn cell_of(tile: TileCoord) -> TileCoord {
    TileCoord::new(tile.x.div_euclid(CELL), tile.y.div_euclid(CELL))
}

fn area_of(tile: TileCoord) -> TileCoord {
    TileCoord::new(tile.x.div_euclid(AREA), tile.y.div_euclid(AREA))
}

fn around(tile: TileCoord) -> impl Iterator<Item = TileCoord> {
    (-1..=1).flat_map(move |dy| {
        (-1..=1)
            .filter(move |&dx| (dx, dy) != (0, 0))
            .map(move |dx| TileCoord::new(tile.x + dx, tile.y + dy))
    })
}

impl Roads {
    #[inline]
    pub(crate) fn contains(&self, tile: &TileCoord) -> bool {
        self.tiles.contains(tile)
    }

    #[inline]
    pub(crate) fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    /// True when `tile` is the first road of its area: only then can
    /// `any_area` answer a way differently from before.
    pub(crate) fn insert(&mut self, tile: TileCoord) -> bool {
        if !self.tiles.insert(tile) {
            return false;
        }
        let cell = cell_of(tile);
        let entry = self.cells.entry(cell).or_default();
        entry.count += 1;
        if entry.count == 1 {
            self.join_networks(cell);
        }
        let mask = self.areas.entry(area_of(tile)).or_default();
        let first = *mask == 0;
        *mask |= cell_bit(cell);
        self.changed(cell);
        first
    }

    /// The first tile and the side of the area `tile` is counted in.
    pub(crate) fn area_around(tile: TileCoord) -> (TileCoord, i32) {
        let area = area_of(tile);
        (TileCoord::new(area.x * AREA, area.y * AREA), AREA)
    }

    pub(crate) fn remove(&mut self, tile: &TileCoord) {
        if self.tiles.remove(tile) {
            let cell = cell_of(*tile);
            if let Some(entry) = self.cells.get_mut(&cell) {
                entry.count -= 1;
            }
            if self.cells.get(&cell).is_some_and(|entry| entry.count == 0)
                && let Some(empty) = self.cells.remove(&cell)
            {
                self.split_network(empty.network, cell);
                let area = area_of(*tile);
                if let Some(mask) = self.areas.get_mut(&area) {
                    *mask &= !cell_bit(cell);
                    if *mask == 0 {
                        self.areas.remove(&area);
                    }
                }
            }
            self.changed(cell);
        }
    }

    /// A patch and its links read their own cell and those beside it.
    fn changed(&mut self, cell: TileCoord) {
        for key in std::iter::once(cell).chain(around(cell)) {
            if let Some(entry) = self.cells.get_mut(&key) {
                entry.patches.take();
            }
        }
    }

    /// Even getting to the first road tile has to fit in the walk.
    fn entry_bounds(from: TileCoord, walk: u64) -> (TileCoord, TileCoord) {
        let r = (walk / u64::from(aoe_map::ORTHOGONAL_COST)).min(i32::MAX as u64) as i32;
        let low = area_of(TileCoord::new(
            from.x.saturating_sub(r),
            from.y.saturating_sub(r),
        ));
        let high = area_of(TileCoord::new(
            from.x.saturating_add(r),
            from.y.saturating_add(r),
        ));
        (low, high)
    }

    /// The areas with a road tile that `keep` admits by their bounds.
    fn areas(
        &self,
        from: TileCoord,
        walk: u64,
        keep: impl Fn(TileCoord, i32) -> bool,
    ) -> impl Iterator<Item = (TileCoord, u16)> {
        let (low, high) = Self::entry_bounds(from, walk);
        // TileCoord sorts by x first, then y.
        self.areas
            .range(low..=high)
            .filter(move |(area, _)| (low.y..=high.y).contains(&area.y))
            .map(|(area, &mask)| (TileCoord::new(area.x * AREA, area.y * AREA), mask))
            .filter(move |&(corner, _)| keep(corner, AREA))
    }

    pub(crate) fn any_area(
        &self,
        from: TileCoord,
        walk: u64,
        keep: impl Fn(TileCoord, i32) -> bool,
    ) -> bool {
        self.areas(from, walk, keep).next().is_some()
    }

    /// The cells of those areas.
    pub(crate) fn cells(
        &self,
        from: TileCoord,
        walk: u64,
        keep: impl Fn(TileCoord, i32) -> bool,
    ) -> impl Iterator<Item = TileCoord> {
        self.areas(from, walk, keep).flat_map(|(corner, mut mask)| {
            let first = cell_of(corner);
            std::iter::from_fn(move || {
                if mask == 0 {
                    return None;
                }
                let bit = mask.trailing_zeros() as i32;
                mask &= mask - 1;
                Some(TileCoord::new(first.x + bit % SIDE, first.y + bit / SIDE))
            })
        })
    }

    /// On a short trip there may be fewer cells within walking distance
    /// than there are networks in the world. Group just these possible
    /// entrances by network. Subsequent links still see the entire road.
    pub(crate) fn local_starts(
        &self,
        from: TileCoord,
        walk: u64,
        keep: impl Fn(TileCoord, i32) -> bool,
    ) -> Option<aoe_map::FastMap<TileCoord, Vec<TileCoord>>> {
        let (low, high) = Self::entry_bounds(from, walk);
        let width = u64::from(low.x.abs_diff(high.x)) + 1;
        let height = u64::from(low.y.abs_diff(high.y)) + 1;
        if width * height * u64::from(u16::BITS) >= self.networks.len() as u64 {
            return None;
        }
        let mut starts = aoe_map::FastMap::<_, Vec<_>>::default();
        for cell in self.cells(from, walk, keep) {
            let key = self.cells[&cell].network;
            starts.entry(key).or_default().push(cell);
        }
        Some(starts)
    }

    /// Storage keys can depend on edit order. Compare networks by
    /// `first` before using a key to fetch the cells.
    pub(crate) fn networks(&self) -> &aoe_map::FastMap<TileCoord, Network> {
        &self.networks
    }

    /// The patches of `cell`.
    pub(crate) fn patches(&self, cell: TileCoord) -> &[Patch] {
        let Some(entry) = self.cells.get(&cell) else {
            return &[];
        };
        entry.patches.get_or_init(|| self.make_patches(cell))
    }

    /// The connected road tiles of `cell`, by their first tile in reading
    /// order, each with its tile nearest to the middle.
    fn groups(&self, cell: TileCoord) -> Vec<(TileCoord, Vec<TileCoord>)> {
        if !self.cells.contains_key(&cell) {
            return Vec::new();
        }
        let corner = TileCoord::new(cell.x * CELL, cell.y * CELL);
        let middle = TileCoord::new(corner.x + CELL / 2, corner.y + CELL / 2);
        let mut left: BTreeSet<_> = (0..CELL * CELL)
            .map(|i| TileCoord::new(corner.x + i % CELL, corner.y + i / CELL))
            .filter(|tile| self.contains(tile))
            .collect();
        let mut groups = Vec::new();
        while let Some(first) = left.pop_first() {
            let mut tiles = vec![first];
            let mut next = 0;
            while let Some(&at) = tiles.get(next) {
                next += 1;
                tiles.extend(around(at).filter(|tile| left.remove(tile)));
            }
            tiles.sort_unstable();
            let at = tiles
                .iter()
                .copied()
                .min_by_key(|&tile| (straight_cost(tile, middle), tile))
                .unwrap_or(first);
            groups.push((at, tiles));
        }
        groups
    }

    fn make_patches(&self, cell: TileCoord) -> Vec<Patch> {
        let groups = self.groups(cell);
        if groups.is_empty() {
            return Vec::new();
        }
        let near: Vec<_> = around(cell).map(|c| (c, self.groups(c))).collect();
        groups
            .into_iter()
            .map(|(at, tiles)| {
                let links = near
                    .iter()
                    .flat_map(|(cell, groups)| {
                        (0u8..)
                            .zip(groups)
                            .map(move |(i, group)| ((*cell, i), group))
                    })
                    .filter_map(|(key, (to, beside))| Some((key, length(at, &tiles, *to, beside)?)))
                    .collect();
                Patch { at, tiles, links }
            })
            .collect()
    }
}

/// Length of the road from `from`, a tile of `here`, to `to`, a tile of
/// `beside`, over those two patches; `None` when they do not touch. A road
/// that clips the corner of a third cell is two links, so that a way over
/// patches is always a way over their tiles.
fn length(from: TileCoord, here: &[TileCoord], to: TileCoord, beside: &[TileCoord]) -> Option<u32> {
    let has =
        |tile: &TileCoord| here.binary_search(tile).is_ok() || beside.binary_search(tile).is_ok();
    let touch = |tile: &TileCoord| around(*tile).any(|next| beside.binary_search(&next).is_ok());
    if !here.iter().any(touch) {
        return None;
    }
    let mut best = BTreeMap::from([(from, 0)]);
    let mut queue = BinaryHeap::from([Reverse((0, from))]);
    while let Some(Reverse((cost, at))) = queue.pop() {
        if at == to {
            return Some(cost);
        }
        if best.get(&at) != Some(&cost) {
            continue;
        }
        for next in around(at).filter(has) {
            let cost = cost + straight_cost(at, next) as u32;
            if best.get(&next).is_none_or(|&old| cost < old) {
                best.insert(next, cost);
                queue.push(Reverse((cost, next)));
            }
        }
    }
    None
}
