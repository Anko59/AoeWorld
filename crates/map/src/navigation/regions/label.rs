//! Classify each step once, then label reversible links with compact arrays.
//! One-way steps and gates stay explicit graph links.
use super::{
    BucketEdges, CELLS, CHUNK, Cells, Labels, LandBucket, RegionGround, RegionTile, Steps,
};
use aoe_core::TileCoord;
use std::hash::{Hash, Hasher};

pub(super) const NEIGHBOURS: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

pub(super) fn origin(key: (i32, i32)) -> TileCoord {
    TileCoord::new(key.0 * CHUNK, key.1 * CHUNK)
}

pub(super) fn index(tile: TileCoord) -> usize {
    (tile.y.rem_euclid(CHUNK) * CHUNK + tile.x.rem_euclid(CHUNK)) as usize
}

pub(super) fn neighbour(cell: usize, direction: usize) -> Option<usize> {
    let (dx, dy) = NEIGHBOURS[direction];
    let (x, y) = (cell as i32 % CHUNK + dx, cell as i32 / CHUNK + dy);
    (x >= 0 && y >= 0 && x < CHUNK && y < CHUNK).then_some((y * CHUNK + x) as usize)
}

#[derive(Clone)]
pub struct Input {
    pub(super) classes: Vec<RegionTile>,
    pub(super) steps: Steps,
    pub(super) signature: u64,
}

/// Capture classes and all directed edges, including the border halo.
/// Edge-only changes (cliffs/decks) participate in the fingerprint.
pub(super) fn input(ground: &dyn RegionGround, key: (i32, i32), size: (i32, i32)) -> Input {
    let Some(base) = ground.chunk(key, size) else {
        return classified(ground, key, size);
    };
    let at = origin(key);
    let special = ground.special_tiles(
        TileCoord::new(at.x - 1, at.y - 1),
        TileCoord::new(at.x + CHUNK, at.y + CHUNK),
    );
    if special.is_empty() {
        return base;
    }
    let input = patched(ground, key, size, &base, &special);
    debug_assert_eq!(
        input.signature,
        classified(ground, key, size).signature,
        "a patched bulk capture differs from the per-tile one at {key:?}"
    );
    input
}

/// `base` with the cells within one tile of a `special` tile classified one
/// by one, exactly as `classified` does: a gate changes only its own class,
/// so only its own and its neighbours' edges can differ from the bulk read.
fn patched(
    ground: &dyn RegionGround,
    key: (i32, i32),
    size: (i32, i32),
    base: &Input,
    special: &[TileCoord],
) -> Input {
    let at = origin(key);
    let inside =
        |t: TileCoord| t.x >= at.x && t.y >= at.y && t.x < at.x + CHUNK && t.y < at.y + CHUNK;
    let mut classes = base.classes.clone();
    for &tile in special.iter().filter(|&&t| inside(t)) {
        classes[index(tile)] = ground.tile(tile);
    }
    let class = |tile: TileCoord| {
        if tile.x < 0 || tile.y < 0 || tile.x >= size.0 || tile.y >= size.1 {
            RegionTile::Blocked
        } else if inside(tile) {
            classes[index(tile)]
        } else {
            ground.tile(tile)
        }
    };
    let near = |t: TileCoord| {
        special
            .iter()
            .any(|s| (s.x - t.x).abs() <= 1 && (s.y - t.y).abs() <= 1)
    };
    let mut edges: Vec<BucketEdges> = (0..CELLS).map(|cell| base.steps.at(cell)).collect();
    for (cell, kind) in classes.iter().enumerate() {
        let tile = TileCoord::new(at.x + cell as i32 % CHUNK, at.y + cell as i32 / CHUNK);
        if !near(tile) {
            continue;
        }
        edges[cell] = BucketEdges::default();
        if *kind == RegionTile::Blocked {
            continue;
        }
        for (bit, (dx, dy)) in NEIGHBOURS.into_iter().enumerate() {
            let next = TileCoord::new(tile.x + dx, tile.y + dy);
            if class(next) != RegionTile::Blocked {
                edges[cell].set(bit, step_bucket(ground, &class, tile, next));
            }
        }
    }
    Input::tagged(classes, edges)
}

/// Every tile's class and directed edges read one by one.
pub(super) fn classified(ground: &dyn RegionGround, key: (i32, i32), size: (i32, i32)) -> Input {
    let at = origin(key);
    let mut classes = Vec::with_capacity(CELLS);
    for y in at.y..at.y + CHUNK {
        for x in at.x..at.x + CHUNK {
            classes.push(if x < size.0 && y < size.1 {
                ground.tile(TileCoord::new(x, y))
            } else {
                RegionTile::Blocked
            });
        }
    }
    let class = |tile: TileCoord| {
        if tile.x < 0 || tile.y < 0 || tile.x >= size.0 || tile.y >= size.1 {
            RegionTile::Blocked
        } else if tile.x >= at.x && tile.y >= at.y && tile.x < at.x + CHUNK && tile.y < at.y + CHUNK
        {
            classes[index(tile)]
        } else {
            ground.tile(tile)
        }
    };
    let mut edges = vec![BucketEdges::default(); CELLS];
    for (cell, kind) in classes.iter().enumerate() {
        if *kind == RegionTile::Blocked {
            continue;
        }
        let tile = TileCoord::new(at.x + cell as i32 % CHUNK, at.y + cell as i32 / CHUNK);
        for (bit, (dx, dy)) in NEIGHBOURS.into_iter().enumerate() {
            let next = TileCoord::new(tile.x + dx, tile.y + dy);
            if class(next) != RegionTile::Blocked {
                edges[cell].set(bit, step_bucket(ground, &class, tile, next));
            }
        }
    }
    Input::tagged(classes, edges)
}

impl Input {
    pub const STEP_OFFSETS: [(i32, i32); 8] = NEIGHBOURS;

    /// An observer without a single discovery in this area uses one of
    /// two masks. Build the ordinary representation and signature once.
    pub fn undiscovered(open: bool) -> Self {
        static OPEN: std::sync::OnceLock<Input> = std::sync::OnceLock::new();
        static CLOSED: std::sync::OnceLock<Input> = std::sync::OnceLock::new();
        if open {
            OPEN.get_or_init(|| Self::new(vec![RegionTile::Open; CELLS], vec![255; CELLS]))
                .clone()
        } else {
            CLOSED
                .get_or_init(|| Self::new(vec![RegionTile::Blocked; CELLS], vec![0; CELLS]))
                .clone()
        }
    }

    /// Water has no gates or directed steps. Read the chunk and one-cell
    /// halo once. Neighbouring bits also say whether both orthogonal
    /// corners of a diagonal can carry the hull.
    pub fn from_water(key: (i32, i32), size: (i32, i32), wet: impl Fn(TileCoord) -> bool) -> Self {
        const SIDE: usize = CHUNK as usize;
        let origin = origin(key);
        let mut rows = [0u64; SIDE + 2];
        for (y, row) in rows.iter_mut().enumerate() {
            let ty = origin.y + y as i32 - 1;
            if !(0..size.1).contains(&ty) {
                continue;
            }
            for x in 0..SIDE + 2 {
                let tx = origin.x + x as i32 - 1;
                if (0..size.0).contains(&tx) && wet(TileCoord::new(tx, ty)) {
                    *row |= 1 << x;
                }
            }
        }
        let mut steps = [None; CELLS];
        for y in 0..SIDE {
            let middle = rows[y + 1];
            let west = middle << 1;
            let east = middle >> 1;
            let north = rows[y];
            let south = rows[y + 2];
            // Bit positions follow NEIGHBOURS. Exclude both halo bits
            // when enumerating origins, but keep them for destinations.
            let links = [
                north & west & (north << 1),
                north,
                north & east & (north >> 1),
                west,
                east,
                south & west & (south << 1),
                south,
                south & east & (south >> 1),
            ];
            let mut active = (middle >> 1) & ((1 << SIDE) - 1);
            while active != 0 {
                let x = active.trailing_zeros() as usize;
                active &= active - 1;
                let mut mask = 0u8;
                for (i, row) in links.iter().enumerate() {
                    mask |= (((row >> (x + 1)) & 1) as u8) << i;
                }
                steps[y * SIDE + x] = Some(mask);
            }
        }
        Self::from_open_steps(&steps)
    }

    /// Capture a 32x32 terrain chunk with no gates or radius restrictions.
    /// A step mask includes neighbours in the halo outside the chunk.
    pub fn from_open_steps(steps: &[Option<u8>; CELLS]) -> Self {
        let classes = steps
            .iter()
            .map(|step| {
                if step.is_some() {
                    RegionTile::Open
                } else {
                    RegionTile::Blocked
                }
            })
            .collect();
        let masks = steps.iter().map(|step| step.unwrap_or_default()).collect();
        Self::new(classes, masks)
    }

    pub(super) fn new(classes: Vec<RegionTile>, masks: Vec<u8>) -> Self {
        let edges = masks
            .into_iter()
            .map(|mask| {
                let mut edges = BucketEdges::default();
                for direction in 0..8 {
                    edges.set(
                        direction,
                        (mask & (1 << direction) != 0).then_some(LandBucket::Large),
                    );
                }
                edges
            })
            .collect();
        Self::tagged(classes, edges)
    }

    fn tagged(classes: Vec<RegionTile>, edges: Vec<BucketEdges>) -> Self {
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        classes.hash(&mut hash);
        edges.hash(&mut hash);
        Self {
            classes,
            steps: Cells::compact(edges),
            signature: hash.finish(),
        }
    }
}

/// The planner's corner rule. Gate permission belongs to graph traversal.
#[cfg(test)]
pub(super) fn step_allowed(
    ground: &dyn RegionGround,
    class: &dyn Fn(TileCoord) -> RegionTile,
    from: TileCoord,
    to: TileCoord,
) -> bool {
    step_bucket(ground, class, from, to).is_some()
}

pub(super) fn step_bucket(
    ground: &dyn RegionGround,
    class: &dyn Fn(TileCoord) -> RegionTile,
    from: TileCoord,
    to: TileCoord,
) -> Option<LandBucket> {
    let mut clearance = ground.edge_bucket(from, to)?;
    if from.x != to.x && from.y != to.y {
        if let Some(clear) = ground.diagonal_override(from, to) {
            return clear.then_some(clearance);
        }
        let horizontal = TileCoord::new(to.x, from.y);
        let vertical = TileCoord::new(from.x, to.y);
        if class(horizontal) == RegionTile::Blocked || class(vertical) == RegionTile::Blocked {
            return None;
        }
        clearance = clearance.min(ground.edge_bucket(from, horizontal)?);
        clearance = clearance.min(ground.edge_bucket(from, vertical)?);
    }
    Some(clearance)
}

pub(super) struct Labelled {
    pub labels: Labels,
    pub gates: Vec<Option<u32>>,
    pub local: Vec<(u16, u16, bool)>,
}

/// Row-order labels over reversible same-class edges. Uniform open chunks
/// keep implicit labels and step masks, rather than per-tile allocations.
pub(super) fn label(input: &Input, bucket: LandBucket) -> Labelled {
    let classes = &input.classes;
    if classes.iter().all(|&class| class == RegionTile::Blocked) {
        return Labelled {
            labels: Cells::Uniform(0),
            gates: Vec::new(),
            local: Vec::new(),
        };
    }
    if matches!(input.steps, Steps::Uniform(BucketEdges::ALL))
        && classes.iter().all(|&c| c == classes[0])
    {
        return Labelled {
            labels: Cells::Uniform(1),
            gates: vec![gate(classes[0])],
            local: Vec::new(),
        };
    }
    let mut labels = vec![0_u16; CELLS];
    let mut gates = Vec::new();
    let mut stack = Vec::new();
    for start in 0..CELLS {
        if labels[start] != 0 || classes[start] == RegionTile::Blocked {
            continue;
        }
        gates.push(gate(classes[start]));
        let region = gates.len() as u16;
        labels[start] = region;
        stack.push(start);
        while let Some(cell) = stack.pop() {
            for direction in 0..8 {
                let Some(next) = neighbour(cell, direction) else {
                    continue;
                };
                if labels[next] == 0
                    && classes[next] == classes[start]
                    && input.steps.at(cell).allows(direction, bucket)
                    && input.steps.at(next).allows(7 - direction, bucket)
                {
                    labels[next] = region;
                    stack.push(next);
                }
            }
        }
    }
    let mut local = Vec::new();
    for cell in 0..CELLS {
        if labels[cell] == 0 {
            continue;
        }
        // E, SW, S and SE own each unordered pair exactly once.
        for direction in [4, 5, 6, 7] {
            let Some(next) = neighbour(cell, direction) else {
                continue;
            };
            let (a, b) = (labels[cell], labels[next]);
            if b == 0 || a == b {
                continue;
            }
            let forward = input.steps.at(cell).allows(direction, bucket);
            let reverse = input.steps.at(next).allows(7 - direction, bucket);
            if forward {
                local.push((a, b, reverse));
            } else if reverse {
                local.push((b, a, false));
            }
        }
    }
    local.sort_unstable();
    local.dedup();
    Labelled {
        labels: Cells::compact(labels),
        gates,
        local,
    }
}

fn gate(class: RegionTile) -> Option<u32> {
    match class {
        RegionTile::Gate(gate) => Some(gate),
        _ => None,
    }
}
