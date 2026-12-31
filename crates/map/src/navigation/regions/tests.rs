use super::*;
use std::collections::VecDeque;

#[path = "tests/bounded.rs"]
mod bounded;
#[path = "tests/rounds.rs"]
mod rounds;
#[path = "tests/scattered.rs"]
mod scattered;
#[path = "tests/spread.rs"]
mod spread;
#[path = "tests/water.rs"]
mod water;

struct Grid {
    size: (i32, i32),
    cells: Vec<RegionTile>,
    owners: BTreeMap<u32, u32>,
    open_gates: BTreeSet<u32>,
    locked_gates: BTreeSet<u32>,
    /// Blocked edges (height walls), stored both ways.
    walls: BTreeSet<(TileCoord, TileCoord)>,
    decks: BTreeSet<(TileCoord, TileCoord)>,
}
impl Grid {
    fn new(width: i32, height: i32) -> Self {
        Self {
            size: (width, height),
            cells: vec![RegionTile::Open; (width * height) as usize],
            owners: BTreeMap::new(),
            open_gates: BTreeSet::new(),
            locked_gates: BTreeSet::new(),
            walls: BTreeSet::new(),
            decks: BTreeSet::new(),
        }
    }
    fn set(&mut self, tile: TileCoord, class: RegionTile) {
        self.cells[(tile.y * self.size.0 + tile.x) as usize] = class;
    }
    fn get(&self, tile: TileCoord) -> RegionTile {
        if tile.x < 0 || tile.y < 0 || tile.x >= self.size.0 || tile.y >= self.size.1 {
            return RegionTile::Blocked;
        }
        self.cells[(tile.y * self.size.0 + tile.x) as usize]
    }
}
impl RegionGround for Grid {
    fn tile(&self, tile: TileCoord) -> RegionTile {
        self.get(tile)
    }
    fn edge_clear(&self, from: TileCoord, to: TileCoord) -> bool {
        !self.walls.contains(&(from, to))
    }
    fn diagonal_override(&self, from: TileCoord, to: TileCoord) -> Option<bool> {
        self.decks.contains(&(from, to)).then_some(true)
    }
    fn gate_owner(&self, gate: u32) -> u32 {
        self.owners[&gate]
    }
    fn gate_open(&self, gate: u32) -> bool {
        self.open_gates.contains(&gate)
    }
    fn gate_locked(&self, gate: u32) -> bool {
        self.locked_gates.contains(&gate)
    }
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u32 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as u32
    }
}

fn random_grid(seed: u64, width: i32, height: i32, percent: u32) -> Grid {
    let mut rng = Lcg(seed);
    let mut grid = Grid::new(width, height);
    for y in 0..height {
        for x in 0..width {
            if rng.next() % 100 < percent {
                grid.set(TileCoord::new(x, y), RegionTile::Blocked);
            }
        }
    }
    for _ in 0..(width * height / 20) {
        let a = TileCoord::new(
            (rng.next() % width as u32) as i32,
            (rng.next() % height as u32) as i32,
        );
        let b = TileCoord::new(a.x + 1, a.y);
        grid.walls.insert((a, b));
        grid.walls.insert((b, a));
    }
    grid
}

/// Reference: a plain 8-neighbour flood with the same step rule, for a
/// player admitted through every gate.
fn reference(grid: &Grid, from: TileCoord) -> BTreeSet<TileCoord> {
    let class = |tile| grid.get(tile);
    let mut seen = BTreeSet::from([from]);
    let mut queue = VecDeque::from([from]);
    while let Some(tile) = queue.pop_front() {
        for (dx, dy) in [
            (-1, -1),
            (0, -1),
            (1, -1),
            (-1, 0),
            (1, 0),
            (-1, 1),
            (0, 1),
            (1, 1),
        ] {
            let next = TileCoord::new(tile.x + dx, tile.y + dy);
            if grid.get(next) != RegionTile::Blocked
                && !seen.contains(&next)
                && label::step_allowed(grid, &class, tile, next)
            {
                seen.insert(next);
                queue.push_back(next);
            }
        }
    }
    seen
}

fn components(regions: &mut Regions, grid: &Grid) -> Vec<Option<u32>> {
    let mut out = Vec::new();
    for y in 0..grid.size.1 {
        for x in 0..grid.size.0 {
            out.push(regions.component(grid, TileCoord::new(x, y)));
        }
    }
    out
}

#[test]
fn incremental_changes_equal_a_fresh_build_in_any_order() {
    let mut grid = random_grid(9, 130, 75, 30);
    let mut regions = Regions::new(130, 75, LandBucket::Small);
    components(&mut regions, &grid);
    let mut rng = Lcg(5);
    let mut changes = Vec::new();
    for _ in 0..300 {
        let tile = TileCoord::new((rng.next() % 130) as i32, (rng.next() % 75) as i32);
        let class = if grid.get(tile) == RegionTile::Blocked {
            RegionTile::Open
        } else {
            RegionTile::Blocked
        };
        grid.set(tile, class);
        changes.push(tile);
        regions.invalidate(tile, TileCoord::new(tile.x + 1, tile.y + 1));
        if rng.next().is_multiple_of(7) {
            regions.flush(&grid);
        }
    }
    let incremental = components(&mut regions, &grid);
    let mut fresh = Regions::new(130, 75, LandBucket::Small);
    assert_eq!(incremental, components(&mut fresh, &grid));
    // Invalidating in the reverse order gives the same canonical roots.
    let mut reversed = Regions::new(130, 75, LandBucket::Small);
    components(&mut reversed, &grid);
    for tile in changes.iter().rev() {
        reversed.invalidate(*tile, TileCoord::new(tile.x + 1, tile.y + 1));
    }
    assert_eq!(incremental, components(&mut reversed, &grid));
}

/// A 20 x 20 walled square at (40, 40) with a 4-tile gate in its south wall.
fn walled_base() -> Grid {
    let mut grid = Grid::new(120, 110);
    for i in 40..60 {
        for tile in [
            TileCoord::new(i, 40),
            TileCoord::new(i, 59),
            TileCoord::new(40, i),
            TileCoord::new(59, i),
        ] {
            grid.set(tile, RegionTile::Blocked);
        }
    }
    for x in 48..52 {
        grid.set(TileCoord::new(x, 59), RegionTile::Gate(7));
    }
    grid.owners.insert(7, 1);
    grid
}

#[path = "tests/edges.rs"]
mod edges;
#[path = "tests/gated_bulk.rs"]
mod gated_bulk;

#[path = "tests/terrain.rs"]
mod terrain;

#[path = "tests/lazy.rs"]
mod lazy;
#[path = "tests/versions.rs"]
mod versions;

#[test]
fn locked_gates_block_owner_and_open_enemies_for_rays_and_cached_regions() {
    for bucket in LandBucket::ALL {
        for open in [false, true] {
            let mut grid = walled_base();
            if open {
                grid.open_gates.insert(7);
            }
            let mut regions = Regions::new(120, 110, bucket);
            let inside = TileCoord::new(50, 45);
            let outside = TileCoord::new(50, 80);
            let north = TileCoord::new(50, 10);
            assert!(regions.reachable(&grid, 1, north, inside));
            let before = regions.stats().relabels;
            grid.locked_gates.insert(7);
            regions.invalidate(TileCoord::new(48, 59), TileCoord::new(52, 60));
            for player in [1, 2] {
                let on_gate = TileCoord::new(50, 59);
                assert!(!regions.reachable(&grid, player, on_gate, on_gate));
                assert!(!regions.reachable(&grid, player, on_gate, north));
                assert!(
                    !regions.reachable(&grid, player, outside, inside),
                    "ray: {bucket:?}, open={open}"
                );
                assert!(
                    !regions.reachable(&grid, player, north, inside),
                    "cached graph: {bucket:?}, open={open}"
                );
            }
            assert_eq!(
                regions.stats().relabels,
                before,
                "locking changes admission, never chunk labels"
            );
            grid.locked_gates.remove(&7);
            regions.invalidate(TileCoord::new(48, 59), TileCoord::new(52, 60));
            assert!(regions.reachable(&grid, 1, north, inside));
            assert_eq!(regions.reachable(&grid, 2, north, inside), open);
        }
    }
}
