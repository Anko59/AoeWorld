//! A free place that the bodies standing round it have closed off.
//!
//! Whoever is in reach of a wall stops there and strikes, so a second row soon
//! stands shut in front of a gap in the first. The gap is free, and no body
//! gets into it: a soldier behind them pressed on for twelve seconds, gave up
//! and took the same wall again, for good.
use super::*;

/// Points a quarter of a tile apart, as the detours of the walkers use them
/// (`movement_step::refinement`).
const STEP: i32 = 256;
/// Whoever gets this many points away from the place, two tiles, is out in the open.
const OUT: i32 = 8;
const SIDE: usize = 2 * OUT as usize + 1;

impl GameWorld {
    /// A place at `goal` nobody holds, and `unit` can get to it past the bodies
    /// standing there.
    pub(in crate::game_world::combat) fn contact_open(
        &self,
        unit: &crate::GameUnit,
        goal: &Goal,
        at: WorldPosition,
    ) -> bool {
        self.contact_unclaimed(unit.id, at) && !self.closed_off(unit, goal, at)
    }

    /// Whether the bodies standing round the free place `at` leave `unit` no way
    /// to it. Only asked of the places at a building, by a soldier who is near:
    /// those who still march there find others standing when they come. Somebody
    /// inside such a pocket does get to the place, so the answer is his own and
    /// is never shared (`targeting::refusals` shares only refusals at units).
    pub(super) fn closed_off(
        &self,
        unit: &crate::GameUnit,
        goal: &Goal,
        at: WorldPosition,
    ) -> bool {
        let near = i64::from(OUT * STEP);
        if !matches!(goal, Goal::Building(_)) || squared(unit.position, at) > near * near {
            return false;
        }
        let Some(&index) = self.lookup.get(&unit.id) else {
            return false;
        };
        let walks = |from: WorldPosition, to: WorldPosition| {
            self.building_step_clear(from.tile_floor(), to.tile_floor())
                && self
                    .unit_position_step_clear(unit.kind, from, to)
                    .unwrap_or(false)
                && self.clear_edge(index, from, to, true)
        };
        if walks(unit.position, at) {
            return false;
        }
        // From the place outwards: a pocket is small, open ground ends the
        // search two tiles out.
        let point = |x: i32, y: i32| WorldPosition::new(at.x + x * STEP, at.y + y * STEP);
        let mut seen = [false; SIDE * SIDE];
        let mut open = vec![(0, 0)];
        seen[SIDE * SIDE / 2] = true;
        while let Some((x, y)) = open.pop() {
            let from = point(x, y);
            let step = i64::from(STEP);
            if x.abs() == OUT
                || y.abs() == OUT
                || squared(from, unit.position) <= 2 * step * step && walks(unit.position, from)
            {
                return false;
            }
            for (dx, dy) in [
                (-1, -1),
                (1, -1),
                (-1, 1),
                (1, 1),
                (0, -1),
                (-1, 0),
                (1, 0),
                (0, 1),
            ] {
                let (x, y) = (x + dx, y + dy);
                let to = point(x, y);
                let seen = &mut seen[(y + OUT) as usize * SIDE + (x + OUT) as usize];
                if !*seen
                    && self.config.valid_ground_position(to)
                    && !self.position_occupied(index, to, true)
                    && walks(from, to)
                {
                    *seen = true;
                    open.push((x, y));
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests;
