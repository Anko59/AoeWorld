use super::*;
use std::cmp::{Reverse, max, min};
use window::CELL;

// Leave smaller catchments for the map-wide pass so that a window edge
// competes with inland saddles before either side fills a province.
const CATCHMENT_AREA: u32 = 10_000;
const NONE: usize = usize::MAX;

#[derive(Clone, Copy)]
pub(super) struct Extent {
    low: TileCoord,
    high: TileCoord,
}

impl Extent {
    pub fn new(tile: TileCoord) -> Self {
        Self {
            low: tile,
            high: tile,
        }
    }

    pub fn join(self, other: Self) -> Self {
        Self {
            low: TileCoord::new(min(self.low.x, other.low.x), min(self.low.y, other.low.y)),
            high: TileCoord::new(
                max(self.high.x, other.high.x),
                max(self.high.y, other.high.y),
            ),
        }
    }

    pub fn fits(self) -> bool {
        self.high.x - self.low.x < MAX_SPAN && self.high.y - self.low.y < MAX_SPAN
    }
}

struct Atom {
    id: u64,
    area: u32,
    extent: Extent,
    elevation: i32,
    coast: bool,
}

struct Bonds {
    parent: Vec<usize>,
    atoms: Vec<Atom>,
}

impl Bonds {
    fn root(&mut self, mut at: usize) -> usize {
        while self.parent[at] != at {
            self.parent[at] = self.parent[self.parent[at]];
            at = self.parent[at];
        }
        at
    }

    fn join(&mut self, a: usize, b: usize, limit: u32, stop: u32) {
        let a = self.root(a);
        let b = self.root(b);
        if a == b {
            return;
        }
        let (a, b) = if self.atoms[a].id < self.atoms[b].id {
            (a, b)
        } else {
            (b, a)
        };
        let left = &self.atoms[a];
        let right = &self.atoms[b];
        let area = left.area + right.area;
        let extent = left.extent.join(right.extent);
        if min(left.area, right.area) < stop && area <= limit && extent.fits() {
            self.parent[b] = a;
            self.atoms[a].area = area;
            self.atoms[a].extent = extent;
        }
    }
}

pub(super) struct Partition {
    pub ids: Vec<u64>,
}

pub(super) fn partition(window: &Window) -> Partition {
    let (claims, mut atoms) = atomize(window);
    let links = land_links(window, &claims);
    // Give coast-following regions room inland to meet the normal area
    // target. Propagation uses land links, so it cannot jump a river or bay.
    for _ in 0..2 {
        let coast: Vec<_> = atoms.iter().map(|atom| atom.coast).collect();
        for &(a, b) in links.keys() {
            if coast[a] || coast[b] {
                atoms[a].coast = true;
                atoms[b].coast = true;
            }
        }
    }
    let mut descent: Vec<_> = (0..atoms.len()).collect();
    let height = |a: usize| (atoms[a].elevation, !atoms[a].coast, atoms[a].id);
    for &(a, b) in links.keys() {
        if height(b) < height(descent[a]) {
            descent[a] = b;
        }
        if height(a) < height(descent[b]) {
            descent[b] = a;
        }
    }
    let mut ordered: Vec<_> = (0..atoms.len()).collect();
    ordered.sort_unstable_by_key(|&a| height(a));
    let mut basins = vec![0; atoms.len()];
    for a in ordered {
        basins[a] = if descent[a] == a {
            a
        } else {
            basins[descent[a]]
        };
    }
    let mut links: Vec<_> = links.into_iter().collect();
    links.sort_unstable_by_key(|&((a, b), (saddle, width))| {
        (
            atoms[a].coast != atoms[b].coast,
            basins[a] != basins[b],
            saddle,
            Reverse(width),
            atoms[a].id,
            atoms[b].id,
        )
    });
    let mut bonds = Bonds {
        parent: (0..atoms.len()).collect(),
        atoms,
    };
    for &((a, b), _) in &links {
        if bonds.atoms[a].coast == bonds.atoms[b].coast && basins[a] == basins[b] {
            bonds.join(a, b, TARGET_AREA, TARGET_AREA);
        }
    }
    for ((a, b), _) in links {
        bonds.join(a, b, TARGET_AREA, CATCHMENT_AREA);
    }
    Partition {
        ids: claims
            .into_iter()
            .map(|atom| {
                if atom == NONE {
                    0
                } else {
                    let root = bonds.root(atom);
                    bonds.atoms[root].id
                }
            })
            .collect(),
    }
}

fn atomize(window: &Window) -> (Vec<usize>, Vec<Atom>) {
    let mut claims = vec![NONE; window.surfaces.len()];
    let mut atoms = Vec::new();
    let mut frontier = Vec::new();
    for cy in (0..window.height).step_by(CELL as usize) {
        for cx in (0..window.width).step_by(CELL as usize) {
            let left = window.origin.x + cx;
            let top = window.origin.y + cy;
            let xs = left..left + CELL.min(window.width - cx);
            let ys = top..top + CELL.min(window.height - cy);
            for y in ys.clone() {
                for x in xs.clone() {
                    let tile = TileCoord::new(x, y);
                    let at = window.index(tile);
                    if !is_unassigned_land(window, &claims, at) {
                        continue;
                    }
                    let mut area = 0;
                    let mut height = 0i64;
                    let mut coast = false;
                    let mut extent = Extent::new(tile);
                    let label = atoms.len();
                    claims[at] = label;
                    frontier.push(at);
                    while let Some(at) = frontier.pop() {
                        let tile = window.tile(at);
                        area += 1;
                        height += i64::from(window.surfaces[at].height);
                        coast |= window.coastal(tile);
                        extent = extent.join(Extent::new(tile));
                        for next in neighbors(tile) {
                            if !xs.contains(&next.x) || !ys.contains(&next.y) {
                                continue;
                            }
                            let at = window.index(next);
                            if is_unassigned_land(window, &claims, at) {
                                claims[at] = label;
                                frontier.push(at);
                            }
                        }
                    }
                    atoms.push(Atom {
                        id: tile_order(window.side, tile),
                        area,
                        extent,
                        elevation: (height / i64::from(area)) as i32,
                        coast,
                    });
                }
            }
        }
    }
    (claims, atoms)
}

fn is_unassigned_land(window: &Window, claims: &[usize], at: usize) -> bool {
    claims[at] == NONE && window.surfaces[at].water == crate::WaterKind::None
}

fn land_links(window: &Window, claims: &[usize]) -> BTreeMap<(usize, usize), (i32, u32)> {
    let mut links = BTreeMap::new();
    let mut link = |a: usize, b: usize| {
        let (left, right) = (claims[a], claims[b]);
        if left == NONE || right == NONE || left == right {
            return;
        }
        let pair = (min(left, right), max(left, right));
        let saddle = max(window.surfaces[a].height, window.surfaces[b].height);
        let entry = links.entry(pair).or_insert((saddle, 0));
        entry.0 = min(entry.0, saddle);
        entry.1 += 1;
    };
    let width = window.width as usize;
    for x in (CELL..window.width).step_by(CELL as usize) {
        for y in 0..window.height {
            let at = y as usize * width + x as usize;
            link(at - 1, at);
        }
    }
    for y in (CELL..window.height).step_by(CELL as usize) {
        for x in 0..window.width {
            let at = y as usize * width + x as usize;
            link(at - width, at);
        }
    }
    links
}
