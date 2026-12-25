//! Finished road tiles, and the network they make for route choice.
//!
//! Tiles are grouped in small cells. The connected road tiles of one cell
//! are a patch, reached through one of its tiles; patches of neighbouring
//! cells that touch are linked at the length of the road between those
//! tiles, over the two patches alone. Patches are worked out when a route first asks and dropped when a
//! tile near them changes. They depend on the road tiles alone, so no route
//! depends on who asked first.
use super::blocked::BlockedTiles;
use aoe_core::TileCoord;
use aoe_map::straight_cost;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, HashMap};
use std::sync::{Arc, PoisonError, RwLock};

/// Side of a cell, in tiles.
pub(crate) const CELL: i32 = 8;
/// Side of an area `areas` counts road tiles in: a whole number of cells.
const AREA: i32 = 4 * CELL;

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
    areas: BTreeMap<TileCoord, u32>,
    patches: RwLock<HashMap<TileCoord, Arc<Vec<Patch>>>>,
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
        let count = self.areas.entry(area_of(tile)).or_default();
        *count += 1;
        let first = *count == 1;
        self.changed(tile);
        first
    }

    /// The first tile and the side of the area `tile` is counted in.
    pub(crate) fn area_around(tile: TileCoord) -> (TileCoord, i32) {
        let area = area_of(tile);
        (TileCoord::new(area.x * AREA, area.y * AREA), AREA)
    }

    pub(crate) fn remove(&mut self, tile: &TileCoord) {
        if self.tiles.remove(tile) {
            let area = area_of(*tile);
            if let Some(count) = self.areas.get_mut(&area) {
                *count -= 1;
                if *count == 0 {
                    self.areas.remove(&area);
                }
            }
            self.changed(*tile);
        }
    }

    /// A patch and its links read their own cell and those beside it.
    fn changed(&mut self, tile: TileCoord) {
        let patches = self
            .patches
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        if patches.is_empty() {
            return;
        }
        let cell = cell_of(tile);
        patches.remove(&cell);
        for beside in around(cell) {
            patches.remove(&beside);
        }
    }

    /// The areas with a road tile that `keep` admits by their bounds: the
    /// first tile and the side.
    fn areas(&self, keep: impl Fn(TileCoord, i32) -> bool) -> impl Iterator<Item = TileCoord> {
        self.areas
            .keys()
            .map(|area| TileCoord::new(area.x * AREA, area.y * AREA))
            .filter(move |&corner| keep(corner, AREA))
    }

    pub(crate) fn any_area(&self, keep: impl Fn(TileCoord, i32) -> bool) -> bool {
        self.areas(keep).next().is_some()
    }

    /// The cells of those areas.
    pub(crate) fn cells(
        &self,
        keep: impl Fn(TileCoord, i32) -> bool,
    ) -> impl Iterator<Item = TileCoord> {
        self.areas(keep).flat_map(|corner| {
            let first = cell_of(corner);
            (0..AREA / CELL).flat_map(move |y| {
                (0..AREA / CELL).map(move |x| TileCoord::new(first.x + x, first.y + y))
            })
        })
    }

    /// The patches of `cell`.
    pub(crate) fn patches(&self, cell: TileCoord) -> Arc<Vec<Patch>> {
        let known = self
            .patches
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&cell)
            .cloned();
        known.unwrap_or_else(|| {
            let made = Arc::new(self.make_patches(cell));
            self.patches
                .write()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(cell, made.clone());
            made
        })
    }

    /// The connected road tiles of `cell`, by their first tile in reading
    /// order, each with its tile nearest to the middle.
    fn groups(&self, cell: TileCoord) -> Vec<(TileCoord, Vec<TileCoord>)> {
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
