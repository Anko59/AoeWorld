//! One observer change applied to one player's sight. A full disc updates
//! every tile of an observer that appears, dies or changes its line of sight;
//! a disc-edge diff updates only the tiles entering and leaving a moved
//! observer. Both leave their sight flips and newly visible tiles in a
//! `Scratch` for the caller's building-watch and resource memory.
use super::Observer;
use super::state::PlayerVision;
use aoe_core::{PlayerId, TileCoord};

/// Working buffers reused across changes; never hashed.
#[derive(Debug, Default)]
pub(super) struct Scratch {
    pub(super) flips: Vec<(TileCoord, bool)>,
    pub(super) entered: Vec<TileCoord>,
}

/// One observer change, in the order the simulation made it.
#[derive(Clone, Copy, Debug)]
pub(super) enum Change {
    /// An observer that appears (`add`) or disappears: its whole disc flips.
    Disc { observer: Observer, add: bool },
    /// A moved observer with the same owner and line of sight.
    Edge { old: Observer, new: Observer },
}

impl Change {
    pub(super) fn player(self) -> PlayerId {
        match self {
            Change::Disc { observer, .. } => observer.player,
            Change::Edge { new, .. } => new.player,
        }
    }
}

impl PlayerVision {
    /// Applies `change` to this player's sight, leaving the sight flips and the
    /// tiles that became visible in `scratch`.
    pub(super) fn apply_change(&mut self, change: Change, size: (i32, i32), scratch: &mut Scratch) {
        match change {
            Change::Disc { observer, add } => self.apply_disc(observer, add, size, scratch),
            Change::Edge { old, new } => self.apply_edge(old, new, size, scratch),
        }
    }

    fn apply_disc(
        &mut self,
        observer: Observer,
        add: bool,
        (width, height): (i32, i32),
        scratch: &mut Scratch,
    ) {
        self.revision += 1;
        let radius = i32::from(observer.los);
        scratch.flips.clear();
        scratch.entered.clear();
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx * dx + dy * dy > radius * radius {
                    continue;
                }
                let tile = TileCoord::new(observer.center.x + dx, observer.center.y + dy);
                if tile.x < 0 || tile.y < 0 || tile.x >= width || tile.y >= height {
                    continue;
                }
                self.tile_work += 1;
                let flipped = if add {
                    self.raise_visible(tile)
                } else {
                    self.lower_visible(tile)
                };
                if !flipped {
                    continue;
                }
                if add {
                    self.set_explored(tile);
                    scratch.entered.push(tile);
                }
                self.touch_overview(tile, add, width, height);
                scratch.flips.push((tile, add));
            }
        }
    }

    /// Subtract each disc's horizontal runs from the other's. Emit gains,
    /// then losses, each in row-major order, just as for full discs.
    fn apply_edge(
        &mut self,
        old: Observer,
        new: Observer,
        (width, height): (i32, i32),
        scratch: &mut Scratch,
    ) {
        self.revision += 1;
        scratch.flips.clear();
        scratch.entered.clear();
        let rows = disc_rows(old.los);
        edge(new.center, old.center, rows, width, height, |tile| {
            self.tile_work += 1;
            if self.raise_visible(tile) {
                self.set_explored(tile);
                scratch.flips.push((tile, true));
                scratch.entered.push(tile);
                self.touch_overview(tile, true, width, height);
            }
        });
        edge(old.center, new.center, rows, width, height, |tile| {
            self.tile_work += 1;
            if self.lower_visible(tile) {
                scratch.flips.push((tile, false));
                self.touch_overview(tile, false, width, height);
            }
        });
    }
}

/// Half-width, inclusive of the last offset, for rows -r to +r. At most
/// 256 tables, shared by every player and worker, independent of map area.
fn disc_rows(los: u8) -> &'static [i32] {
    use std::sync::OnceLock;
    static ROWS: [OnceLock<Box<[i32]>>; 256] = [const { OnceLock::new() }; 256];
    ROWS[usize::from(los)].get_or_init(|| {
        let r = i32::from(los);
        (-r..=r).map(|y| (r * r - y * y).isqrt()).collect()
    })
}

fn edge(
    from: TileCoord,
    other: TileCoord,
    rows: &[i32],
    width: i32,
    height: i32,
    mut visit: impl FnMut(TileCoord),
) {
    let radius = (rows.len() / 2) as i32;
    for (row, &half) in rows.iter().enumerate() {
        let y = from.y + row as i32 - radius;
        if y < 0 || y >= height {
            continue;
        }
        let left = (from.x - half).max(0);
        let right = (from.x + half + 1).min(width);
        let covered = rows.get((y - other.y + radius) as usize);
        let (lo, hi) = covered.map_or((right, right), |&w| (other.x - w, other.x + w + 1));
        for x in left..right.min(lo) {
            visit(TileCoord::new(x, y));
        }
        for x in left.max(hi)..right {
            visit(TileCoord::new(x, y));
        }
    }
}
