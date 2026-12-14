//! The build-site search: the nearest free footprint around a tile.
use crate::catalog::Ground;
use crate::{model::BuildingKind, world::World};
use aoe_core::{TileCoord, TileRect};

impl World {
    /// A tile for a new `kind` building near `near`, or `None`: every footprint
    /// tile explored exactly (not inferred from the overview), walkable and
    /// free of resources and known buildings, with
    /// `gap` free tiles around so villagers can still pass. A top-left tile in
    /// `avoid` is never returned: a caller whose nearest site was refused asks
    /// again without it and gets the next one, not the same one forever.
    pub fn find_build_site(
        &self,
        kind: BuildingKind,
        near: TileCoord,
        max_radius: i32,
        gap: i32,
        avoid: &[TileCoord],
    ) -> Option<TileCoord> {
        if kind == BuildingKind::Bridge {
            return None;
        }
        let side = kind.side();
        let depth = kind.depth();
        // Only what overlaps the farthest candidate grown by its gap can block.
        let reach = max_radius.max(0) + side.max(depth) + gap.max(0);
        let area = TileRect::new(
            TileCoord::new(near.x - reach, near.y - reach),
            TileCoord::new(near.x + reach + 1, near.y + reach + 1),
        );
        let occupied = self.occupied(area);
        // Refused sites outside the searched square cannot match; the rest go
        // in a set, so each candidate is one lookup, not a scan of the list.
        let avoid: std::collections::HashSet<TileCoord> = avoid
            .iter()
            .copied()
            .filter(|tile| (tile.x - near.x).abs().max((tile.y - near.y).abs()) <= max_radius)
            .collect();
        // Candidates and their footprints stay within `reach` of `near`; the
        // chunks under them are looked up once each, as the search needs them.
        let mut chunks = SiteChunks::new(self, area);
        for radius in 0..=max_radius {
            for dy in -radius..=radius {
                // A ring: its top and bottom rows whole, else its two ends.
                let step = if dy.abs() == radius { 1 } else { 2 * radius };
                let mut dx = -radius;
                while dx <= radius {
                    let origin = TileCoord::new(near.x + dx, near.y + dy);
                    let rect = TileRect::from_xywh(origin.x, origin.y, side, depth);
                    if !avoid.contains(&origin)
                        && self.site_is_free(kind, rect, gap, &occupied, &mut chunks)
                    {
                        return Some(origin);
                    }
                    dx += step.max(1);
                }
            }
        }
        None
    }

    /// The tiles of `area` under a known building, a resource that still holds
    /// something or a relic on the ground: what a new footprint, grown by its
    /// gap, may not touch.
    fn occupied(&self, area: TileRect) -> Occupied {
        let mut occupied = Occupied::new(area, self.width, self.height);
        for building in self.buildings.values() {
            occupied.mark(building.footprint);
        }
        let starting = self
            .amounts
            .range(crate::catalog::STARTING_ID_BASE..)
            .filter_map(|(id, _)| crate::catalog::Node::from_starting_id(*id))
            .filter(|node| area.contains(node.tile));
        for node in self.catalog.nodes_in(area).chain(starting) {
            let remaining = self.amounts.get(&node.id).copied().unwrap_or(node.initial);
            if remaining > 0 {
                occupied.mark(TileRect::from_xywh(node.tile.x, node.tile.y, 1, 1));
            }
        }
        for relic in self.relics().into_iter().flat_map(|view| &view.ground) {
            let tile = relic.position.tile_floor();
            occupied.mark(TileRect::from_xywh(tile.x, tile.y, 1, 1));
        }
        occupied.seal();
        occupied
    }

    fn site_is_free(
        &self,
        kind: BuildingKind,
        rect: TileRect,
        gap: i32,
        occupied: &Occupied,
        chunks: &mut SiteChunks<'_>,
    ) -> bool {
        if rect.min.x < 2
            || rect.min.y < 2
            || rect.max.x > self.width - 2
            || rect.max.y > self.height - 2
        {
            return false;
        }
        // One read says whether anything stands within the gap: in a built-up
        // town that refuses most candidates before their ground is looked at.
        let grown = TileRect::new(
            TileCoord::new(rect.min.x - gap, rect.min.y - gap),
            TileCoord::new(rect.max.x + gap, rect.max.y + gap),
        );
        if occupied.any(grown) {
            return false;
        }
        let (mut dry, mut wet) = (false, false);
        for y in rect.min.y..rect.max.y {
            for x in rect.min.x..rect.max.x {
                let (explored, ground) = chunks.tile(TileCoord::new(x, y));
                if !explored {
                    return false;
                }
                let Some(ground) = ground else {
                    return false;
                };
                if kind == BuildingKind::Dock {
                    let (land, water) = (ground.dry(), ground.water());
                    if !land && !water {
                        return false;
                    }
                    dry |= land;
                    wet |= water;
                } else if !ground.passable() {
                    return false;
                }
            }
        }
        kind != BuildingKind::Dock || (dry && wet)
    }
}

/// Which tiles of one search's area something stands on, as a summed-area
/// table: marking is one write per tile, and "does anything overlap this
/// rectangle" is four reads, however many buildings and trees the area holds.
/// The search used to compare every candidate with every one of them.
pub(crate) struct Occupied {
    /// The searched area clipped to the map; nothing stands outside the map.
    min: TileCoord,
    width: i32,
    height: i32,
    /// `(width + 1) * (height + 1)` cells: marks at `(x + 1, y + 1)` until
    /// `seal`, then the count of marked tiles above and left of each corner.
    sums: Vec<u32>,
}

impl Occupied {
    pub(crate) fn new(area: TileRect, map_width: i32, map_height: i32) -> Self {
        let min = TileCoord::new(area.min.x.max(0), area.min.y.max(0));
        let width = (area.max.x.min(map_width) - min.x).max(0);
        let height = (area.max.y.min(map_height) - min.y).max(0);
        Self {
            min,
            width,
            height,
            sums: vec![0; ((width + 1) * (height + 1)) as usize],
        }
    }

    /// `rect` in the table's own coordinates, clipped to it.
    fn clip(&self, rect: TileRect) -> (i32, i32, i32, i32) {
        (
            (rect.min.x - self.min.x).clamp(0, self.width),
            (rect.min.y - self.min.y).clamp(0, self.height),
            (rect.max.x - self.min.x).clamp(0, self.width),
            (rect.max.y - self.min.y).clamp(0, self.height),
        )
    }

    fn at(&self, x: i32, y: i32) -> usize {
        (y * (self.width + 1) + x) as usize
    }

    /// Something stands on every tile of `rect` (the part inside the area).
    pub(crate) fn mark(&mut self, rect: TileRect) {
        let (x0, y0, x1, y1) = self.clip(rect);
        for y in y0..y1 {
            for x in x0..x1 {
                let at = self.at(x + 1, y + 1);
                self.sums[at] = 1;
            }
        }
    }

    /// Turns the marks into sums; call once, after the last `mark`.
    pub(crate) fn seal(&mut self) {
        for y in 1..=self.height {
            let mut row = 0;
            for x in 1..=self.width {
                row += self.sums[self.at(x, y)];
                let above = self.sums[self.at(x, y - 1)];
                let at = self.at(x, y);
                self.sums[at] = row + above;
            }
        }
    }

    /// Whether a marked tile lies in `rect`.
    pub(crate) fn any(&self, rect: TileRect) -> bool {
        let (x0, y0, x1, y1) = self.clip(rect);
        if x0 >= x1 || y0 >= y1 {
            return false;
        }
        let inside = self.sums[self.at(x1, y1)] + self.sums[self.at(x0, y0)]
            - self.sums[self.at(x1, y0)]
            - self.sums[self.at(x0, y1)];
        inside > 0
    }
}

/// The fog and ground chunks under one build-site search, each looked up the
/// first time a tile in it is read: a tile read is then an array index, not
/// two ordered-map walks.
struct SiteChunks<'a> {
    world: &'a World,
    /// Chunk coordinates of the first cached chunk, and the cache's width.
    first: (i32, i32),
    width: i32,
    cache: Vec<Option<ChunkPair<'a>>>,
}

/// One chunk's exact-fog bits (`None`: never seen) and ground (`None`: unread).
type ChunkPair<'a> = (Option<&'a [u8; 1024]>, Option<&'a [Ground; 1024]>);

impl<'a> SiteChunks<'a> {
    const SIDE: i32 = 32;

    /// A lazy cache of the chunks under `area`, clipped to the map.
    fn new(world: &'a World, area: TileRect) -> Self {
        let chunk = |t: i32| t.max(0).div_euclid(Self::SIDE);
        let (x, y) = (chunk(area.min.x), chunk(area.min.y));
        let last = |t: i32, side: i32| chunk((t - 1).min(side - 1));
        let (cols, rows) = (
            last(area.max.x, world.width) - x + 1,
            last(area.max.y, world.height) - y + 1,
        );
        Self {
            world,
            first: (x, y),
            width: cols.max(0),
            cache: vec![None; (cols.max(0) * rows.max(0)) as usize],
        }
    }

    /// Whether `tile` is explored exactly, and its ground if that chunk is read.
    /// `tile` lies inside the map: the caller has rejected edge sites.
    fn tile(&mut self, tile: TileCoord) -> (bool, Option<Ground>) {
        let key = (tile.x.div_euclid(Self::SIDE), tile.y.div_euclid(Self::SIDE));
        let slot = (key.1 - self.first.1) * self.width + key.0 - self.first.0;
        let world = self.world;
        let (fog, ground) = *self.cache[slot as usize]
            .get_or_insert_with(|| (world.fog.exact_chunk(key), world.catalog.ground_chunk(key)));
        let at =
            (tile.y.rem_euclid(Self::SIDE) * Self::SIDE + tile.x.rem_euclid(Self::SIDE)) as usize;
        let explored = world.fog.disabled() || fog.is_some_and(|bits| bits[at] != 0);
        (explored, ground.map(|tiles| tiles[at]))
    }
}
