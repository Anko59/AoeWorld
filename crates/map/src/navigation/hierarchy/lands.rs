//! Static land of a prepared package, the twin of `water.rs`: the ground a
//! walker can cross on the bare map, joined across chunk borders once, when
//! the snapshot is installed. Trees, buildings and gates only take ground
//! away, and a diagonal step counts here without its two corners, so lands
//! join too much and never too little. Bridges are the one thing that adds
//! ground: `Crossings` joins the lands they touch. Two tiles on lands that
//! nothing joins can therefore never be walked between (#2434: such a
//! question flooded a whole continent inside one tick to find that out).
use super::static_data::WalkRun;
use super::water::{Bodies, find};
use super::*;
use std::sync::Mutex;

const SIDE: usize = CHUNK_TILES as usize;
/// Present, passable and with a walkable surface (`WalkRun::flags`).
const GROUND: u8 = 1 | 2 | 4;

/// Walkable tiles `start..end` of one chunk row, at one height, and the
/// chunk's own number of the land they belong to.
#[derive(Clone, Copy)]
struct Strip {
    row: usize,
    start: usize,
    end: usize,
    height: i16,
    land: u16,
}

fn level(a: i16, b: i16) -> bool {
    a.abs_diff(b) <= 1
}

fn join(parents: &mut [u32], a: u32, b: u32) {
    let (a, b) = (find(parents, a), find(parents, b));
    parents[a.max(b) as usize] = a.min(b);
}

/// The strips of one chunk in row order, and how many lands they form.
fn strips(runs: impl Iterator<Item = WalkRun>) -> (Vec<Strip>, u16) {
    let mut strips = Vec::new();
    let mut start = 0_usize;
    for run in runs {
        let end = usize::from(run.end);
        if run.flags & GROUND == GROUND {
            for row in start / SIDE..end.div_ceil(SIDE) {
                strips.push(Strip {
                    row,
                    start: start.max(row * SIDE) - row * SIDE,
                    end: end.min((row + 1) * SIDE) - row * SIDE,
                    height: run.height,
                    land: 0,
                });
            }
        }
        start = end;
    }
    let mut parents: Vec<u32> = (0..strips.len() as u32).collect();
    // The first strip of the row above that the next strips can still touch.
    let mut above = 0;
    for (at, strip) in strips.iter().enumerate() {
        if let Some(left) = at.checked_sub(1).map(|left| &strips[left])
            && left.row == strip.row
            && left.end == strip.start
            && level(left.height, strip.height)
        {
            join(&mut parents, at as u32 - 1, at as u32);
        }
        while above < at
            && (strips[above].row + 1 < strip.row
                || (strips[above].row + 1 == strip.row && strips[above].end < strip.start))
        {
            above += 1;
        }
        for (other, touching) in strips[above..at].iter().enumerate() {
            if touching.row + 1 != strip.row || touching.start > strip.end {
                break;
            }
            if level(touching.height, strip.height) {
                join(&mut parents, (above + other) as u32, at as u32);
            }
        }
    }
    let mut lands = 0;
    for at in 0..strips.len() {
        // A root is the first strip of its land, so it has its number already.
        let root = find(&mut parents, at as u32) as usize;
        strips[at].land = if root == at {
            lands += 1;
            lands - 1
        } else {
            strips[root].land
        };
    }
    (strips, lands)
}

/// Land and height of each tile along a chunk's border.
type Border = [Option<(u32, i16)>; SIDE];

#[derive(Clone, Copy, Default)]
struct Borders {
    north: Border,
    south: Border,
    west: Border,
    east: Border,
}

impl Borders {
    fn of(strips: &[Strip], first: u32) -> Self {
        let mut borders = Self::default();
        for strip in strips {
            let here = Some((first + u32::from(strip.land), strip.height));
            if strip.row == 0 {
                borders.north[strip.start..strip.end].fill(here);
            }
            if strip.row == SIDE - 1 {
                borders.south[strip.start..strip.end].fill(here);
            }
            if strip.start == 0 {
                borders.west[strip.row] = here;
            }
            if strip.end == SIDE {
                borders.east[strip.row] = here;
            }
        }
        borders
    }
}

/// Joins the lands that touch along a border, straight or corner to corner.
fn join_borders(parents: &mut [u32], mine: &Border, theirs: &Border) {
    for (at, here) in mine.iter().enumerate() {
        for there in &theirs[at.saturating_sub(1)..(at + 2).min(SIDE)] {
            join_tiles(parents, *here, *there);
        }
    }
}

fn join_tiles(parents: &mut [u32], a: Option<(u32, i16)>, b: Option<(u32, i16)>) {
    if let (Some((a, height)), Some((b, other))) = (a, b)
        && level(height, other)
    {
        join(parents, a, b);
    }
}

/// The lands of a whole snapshot, and which of them today's bridges join.
#[derive(Debug)]
pub(super) struct Lands {
    bodies: Bodies,
    crossings: Mutex<Crossings>,
}

impl Lands {
    /// `chunk(at)` gives the ground runs of chunk `at`, row-major. Each chunk
    /// joins its west, north and corner neighbours.
    pub(super) fn build<I: Iterator<Item = WalkRun>>(
        side: usize,
        chunk: impl Fn(usize) -> I,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<Self> {
        let mut first = Vec::with_capacity(side * side + 1);
        let mut parents: Vec<u32> = Vec::new();
        let mut above = vec![Border::default(); side];
        for y in 0..side {
            if cancelled() {
                return Err(EnvironmentPageError::Cancelled);
            }
            let mut row = Vec::with_capacity(side);
            let mut west = Border::default();
            for x in 0..side {
                let base = parents.len() as u32;
                first.push(base);
                let (strips, lands) = strips(chunk(y * side + x));
                parents.extend(base..base + u32::from(lands));
                let borders = Borders::of(&strips, base);
                join_borders(&mut parents, &borders.west, &west);
                join_borders(&mut parents, &borders.north, &above[x]);
                if x > 0 {
                    join_tiles(&mut parents, borders.north[0], above[x - 1][SIDE - 1]);
                }
                if x + 1 < side {
                    join_tiles(&mut parents, borders.north[SIDE - 1], above[x + 1][0]);
                }
                row.push(borders.south);
                west = borders.east;
            }
            above = row;
        }
        first.push(parents.len() as u32);
        Ok(Self {
            bodies: Bodies::joined(first, parents),
            crossings: Mutex::default(),
        })
    }

    /// The land under tile `at` of `chunk`, read from the chunk's `runs`;
    /// `None` where no walker can stand.
    pub(super) fn land(
        &self,
        chunk: usize,
        runs: impl Iterator<Item = WalkRun>,
        at: usize,
    ) -> Option<u32> {
        let (row, x) = (at / SIDE, at % SIDE);
        let (strips, _) = strips(runs);
        let strip = strips
            .iter()
            .find(|strip| strip.row == row && (strip.start..strip.end).contains(&x))?;
        self.bodies.body(chunk, strip.land + 1)
    }

    /// See `MapChunkGenerator::lands_apart`; `land` finds a tile's land.
    pub(super) fn apart(
        &self,
        overlay: &ResourceOverlay,
        [from, to]: [TileCoord; 2],
        land: impl Fn(TileCoord) -> Option<u32>,
    ) -> bool {
        // A tile on a deck has no land of its own: it stays an open question.
        if [from, to].map(|tile| overlay.bridge_connections(tile)) != [None; 2] {
            return false;
        }
        let (Some(a), Some(b)) = (land(from), land(to)) else {
            return false;
        };
        if a == b {
            return false;
        }
        let mut crossings = self
            .crossings
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if crossings.bridges != overlay.bridge_stamp() {
            *crossings = Crossings::read(overlay, land);
        }
        !crossings.joined(a, b)
    }

    pub(super) fn heap_bytes(&self) -> usize {
        self.bodies.heap_bytes()
    }
}

/// Lands joined by the bridges of one overlay, by group. A land without a
/// bridge has no group. `bridges` names the bridges read; all zero is none.
#[derive(Debug, Default)]
struct Crossings {
    bridges: [u8; 32],
    groups: BTreeMap<u32, u32>,
}

impl Crossings {
    /// Every deck tile joins the tiles it leads to, and a bank the land it
    /// lies on. A bank without a land still joins two bridges.
    fn read(overlay: &ResourceOverlay, land: impl Fn(TileCoord) -> Option<u32>) -> Self {
        let mut parents: Vec<u32> = Vec::new();
        let mut tiles = BTreeMap::new();
        let mut lands = BTreeMap::new();
        let add = |parents: &mut Vec<u32>| {
            let node = parents.len() as u32;
            parents.push(node);
            node
        };
        for (tile, next) in overlay.deck_steps() {
            let deck = *tiles.entry(tile).or_insert_with(|| add(&mut parents));
            let to = *tiles.entry(next).or_insert_with(|| add(&mut parents));
            join(&mut parents, deck, to);
            if overlay.bridge_connections(next).is_none()
                && let Some(land) = land(next)
            {
                let land = *lands.entry(land).or_insert_with(|| add(&mut parents));
                join(&mut parents, to, land);
            }
        }
        Self {
            bridges: overlay.bridge_stamp(),
            groups: lands
                .into_iter()
                .map(|(land, node)| (land, find(&mut parents, node)))
                .collect(),
        }
    }

    fn joined(&self, a: u32, b: u32) -> bool {
        let group = self.groups.get(&a);
        group.is_some() && group == self.groups.get(&b)
    }
}

impl MapChunkGenerator {
    /// True only when no walk can ever join the two tiles: they lie on
    /// different lands of the installed package snapshot, and no bridge of
    /// `overlay` leads from one to the other. False proves nothing.
    pub(crate) fn lands_apart(
        &self,
        overlay: &ResourceOverlay,
        from: TileCoord,
        to: TileCoord,
    ) -> bool {
        self.static_navigation()
            .get()
            .is_some_and(|snapshot| snapshot.lands_apart(overlay, from, to))
    }
}
