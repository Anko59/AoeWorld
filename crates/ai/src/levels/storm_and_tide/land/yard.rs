//! The ground round a site as people walk on it.
use super::super::around;
use aoe_sdk::{TileCoord, TileRect, World};

/// `land_reachable` knows rivers and cliffs only, not Houses and trees: two of our towns closed
/// themselves in with their own Houses at a forest and stood still for an hour.
pub(super) struct Yard {
    min: TileCoord,
    free: Vec<bool>,
}

const YARD: i32 = 26;
const SIDE: i32 = 2 * YARD + 1;

impl Yard {
    pub(super) fn new(world: &World, middle: TileCoord, buildings: &[TileRect]) -> Self {
        let area = around(middle, YARD);
        let min = area.min;
        let mut free = vec![false; (SIDE * SIDE) as usize];
        for y in 0..SIDE {
            for x in 0..SIDE {
                let at = TileCoord::new(min.x + x, min.y + y);
                free[(y * SIDE + x) as usize] = world.passable(at) == Some(true);
            }
        }
        let mut yard = Self { min, free };
        for n in world.resources_in(None, area) {
            yard.close(around(n.tile, 0));
        }
        for b in buildings {
            yard.close(*b);
        }
        yard
    }

    fn index(&self, at: TileCoord) -> Option<usize> {
        let (x, y) = (at.x - self.min.x, at.y - self.min.y);
        ((0..SIDE).contains(&x) && (0..SIDE).contains(&y)).then_some((y * SIDE + x) as usize)
    }

    fn close(&mut self, area: TileRect) {
        for y in area.min.y.max(self.min.y)..area.max.y.min(self.min.y + SIDE) {
            for x in area.min.x.max(self.min.x)..area.max.x.min(self.min.x + SIDE) {
                if let Some(i) = self.index(TileCoord::new(x, y)) {
                    self.free[i] = false;
                }
            }
        }
    }

    /// Every tile one can walk to from here, and how many they are.
    fn flood(&self, from: TileCoord) -> (Vec<bool>, usize) {
        let mut seen = vec![false; self.free.len()];
        let mut open = Vec::new();
        if let Some(i) = self.index(from).filter(|i| self.free[*i]) {
            seen[i] = true;
            open.push(i as i32);
        }
        let mut count = 0;
        while let Some(i) = open.pop() {
            count += 1;
            let (x, y) = (i % SIDE, i / SIDE);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (x + dx, y + dy);
                if (0..SIDE).contains(&nx) && (0..SIDE).contains(&ny) {
                    let n = (ny * SIDE + nx) as usize;
                    if self.free[n] && !seen[n] {
                        seen[n] = true;
                        open.push(n as i32);
                    }
                }
            }
        }
        (seen, count)
    }

    /// The walker gets to the site, and the building closes nobody in.
    pub(super) fn allows(&mut self, area: TileRect, walker: TileCoord, solid: bool) -> bool {
        let rim = |r: TileRect| {
            let xs = (r.min.x..r.max.x)
                .flat_map(move |x| [TileCoord::new(x, r.min.y - 1), TileCoord::new(x, r.max.y)]);
            let ys = (r.min.y..r.max.y)
                .flat_map(move |y| [TileCoord::new(r.min.x - 1, y), TileCoord::new(r.max.x, y)]);
            xs.chain(ys).collect::<Vec<_>>()
        };
        let inside = self.index(walker).is_some();
        let mut found = None;
        for at in rim(area) {
            if self.index(at).is_none_or(|i| !self.free[i]) {
                continue;
            }
            let (seen, count) = self.flood(at);
            let met = around(walker, 1);
            let comes = (met.min.y..met.max.y).any(|y| {
                (met.min.x..met.max.x)
                    .any(|x| self.index(TileCoord::new(x, y)).is_some_and(|i| seen[i]))
            });
            if if inside { comes } else { count > 250 } {
                found = Some(count);
                break;
            }
        }
        let Some(before) = found else { return false };
        if !solid {
            return true;
        }
        let kept = self.free.clone();
        self.close(area);
        let after = rim(area)
            .into_iter()
            .map(|at| self.flood(at).1)
            .max()
            .unwrap_or(0);
        self.free = kept;
        let size = (area.width() * area.height()) as usize;
        after + size + 5 >= before
    }
}
