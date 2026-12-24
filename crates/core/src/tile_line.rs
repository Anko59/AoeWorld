//! Shared geometry of walls, roads and gates for the orders and their previews.
use crate::{MAX_WORLD_DIMENSION_TILES, TileCoord, TileRect};

#[derive(Clone, Copy)]
pub struct TileLine {
    from: TileCoord,
    delta: (i64, i64),
    steps: usize,
}

impl TileLine {
    pub fn new(from: TileCoord, to: TileCoord) -> Option<Self> {
        if ![from, to].into_iter().all(|tile| {
            TileRect::from_xywh(tile.x, tile.y, 1, 1)
                .valid(MAX_WORLD_DIMENSION_TILES, MAX_WORLD_DIMENSION_TILES)
        }) {
            return None;
        }
        let delta = (
            i64::from(to.x) - i64::from(from.x),
            i64::from(to.y) - i64::from(from.y),
        );
        let steps = delta.0.unsigned_abs().max(delta.1.unsigned_abs()) as usize;
        Some(Self { from, delta, steps })
    }

    pub fn count(self) -> usize {
        self.steps + 1
    }

    pub fn tiles(self) -> impl ExactSizeIterator<Item = TileCoord> {
        (0..self.count()).map(move |index| self.tile(index))
    }

    pub fn tile(self, index: usize) -> TileCoord {
        assert!(index <= self.steps, "tile index outside line");
        if self.steps == 0 {
            return self.from;
        }
        let steps = self.steps as i64;
        let offset =
            |delta: i64| ((delta * index as i64 + delta.signum() * (steps / 2)) / steps) as i32;
        TileCoord::new(
            self.from.x + offset(self.delta.0),
            self.from.y + offset(self.delta.1),
        )
    }

    /// A line advances by one tile on its dominant axis at every step.
    pub fn index_of(self, tile: TileCoord) -> Option<usize> {
        let index = if self.delta.0.abs() >= self.delta.1.abs() {
            self.from.x.abs_diff(tile.x)
        } else {
            self.from.y.abs_diff(tile.y)
        } as usize;
        (index <= self.steps && self.tile(index) == tile).then_some(index)
    }
}

/// Does a gate of `length` tiles placed at `origin` run along y? It follows the
/// wall it covers, else the gap it closes between two wall ends, else the wall
/// around it; with no wall near it runs along x.
pub fn gate_follows_y(origin: TileCoord, length: i32, barrier: impl Fn(TileCoord) -> bool) -> bool {
    let at = |x: i32, y: i32| {
        barrier(TileCoord::new(
            origin.x.saturating_add(x),
            origin.y.saturating_add(y),
        ))
    };
    let count = |tiles: &mut dyn Iterator<Item = bool>| tiles.filter(|found| *found).count();
    // Pairs of neighbouring wall tiles give a wall's course: one tile alone
    // may be a wall the gate would only cross.
    let covered = [
        count(&mut (1..length).map(|i| at(i - 1, 0) && at(i, 0))),
        count(&mut (1..length).map(|i| at(0, i - 1) && at(0, i))),
    ];
    if covered[0] != covered[1] {
        return covered[1] > covered[0];
    }
    let ends = [
        count(&mut [at(-1, 0), at(length, 0)].into_iter()),
        count(&mut [at(0, -1), at(0, length)].into_iter()),
    ];
    // A corner beside a gap has as much wall across the gap as along it.
    if (ends[0] == 2) != (ends[1] == 2) {
        return ends[1] == 2;
    }
    let near = || (-2..=2).flat_map(|a| (-2..2).map(move |b| (a, b)));
    let course = [
        count(&mut near().map(|(a, b)| at(b, a) && at(b + 1, a))),
        count(&mut near().map(|(a, b)| at(a, b) && at(a, b + 1))),
    ];
    if course[0] != course[1] {
        return course[1] > course[0];
    }
    ends[1] > ends[0]
}
