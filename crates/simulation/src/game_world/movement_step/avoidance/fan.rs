//! A blocked mover can try the headings on a worker. Before accepting
//! its choice, check the bodies that refused the earlier headings and
//! sweep the chosen one against live traffic. Terrain cannot change
//! during movement. A changed answer reopens the whole choice.
use super::super::collision::Contact;
use super::{GameWorld, WorldPosition, delta};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Fan {
    from: WorldPosition,
    proposed: WorldPosition,
    budget: i64,
    side: i64,
    yield_back: bool,
    wide_escape: bool,
}

#[derive(Clone, Debug)]
pub(in crate::game_world::movement_step) struct Sidestep {
    fan: Fan,
    refused: Vec<Contact>,
    to: WorldPosition,
}

impl Fan {
    fn choose(self, mut clear: impl FnMut(WorldPosition) -> bool) -> WorldPosition {
        let Self {
            from,
            proposed,
            budget,
            side,
            yield_back,
            wide_escape,
        } = self;
        let (dx, dy) = delta(proposed, from);
        let (rx, ry) = (-dy * side, dx * side);
        // A quarter turn keeps the length, so the eight steps have three
        // lengths between them. Zero marks a step that is not tried.
        let length = |x, y| i64::from(crate::game_path::segment_length(x, y));
        let straight = length(dx, dy);
        let diagonal = length(dx + rx, dy + ry);
        let wide = if wide_escape {
            length(2 * rx - dx, 2 * ry - dy)
        } else {
            0
        };
        let (back, slant) = if yield_back {
            (straight, diagonal)
        } else {
            (0, 0)
        };
        for (x, y, length) in [
            (dx + rx, dy + ry, diagonal),
            (rx, ry, straight),
            (dx - rx, dy - ry, diagonal),
            (-rx, -ry, straight),
            (rx - dx, ry - dy, slant),
            (2 * rx - dx, 2 * ry - dy, wide),
            (-dx - 2 * rx, -dy - 2 * ry, wide),
            (-dx, -dy, back),
        ] {
            if length == 0 || (x == 0 && y == 0) {
                continue;
            }
            let next = WorldPosition::new(
                from.x + (x * budget / length) as i32,
                from.y + (y * budget / length) as i32,
            );
            if next != from && clear(next) {
                return next;
            }
        }
        from
    }
}

impl GameWorld {
    pub(super) fn step_fan(&self, index: usize, proposed: WorldPosition) -> Option<Fan> {
        let stored = &self.units[index];
        let from = stored.state.position;
        if from == proposed {
            return None;
        }
        let (dx, dy) = delta(proposed, from);
        let yield_back = stored.obstruction.is_some_and(|o| o.blocked >= 32);
        Some(Fan {
            from,
            proposed,
            budget: (dx * dx + dy * dy).isqrt(),
            side: i64::from(stored.obstruction.map_or(1, |o| o.side)),
            yield_back,
            wide_escape: yield_back
                && (stored.formation.is_some() || stored.state.attack_target.is_none()),
        })
    }

    fn side_ground(&self, index: usize, from: WorldPosition, to: WorldPosition) -> bool {
        self.unit_position_step_clear(self.units[index].state.kind, from, to)
            .unwrap_or(false)
            && self.building_step_clear(from.tile_floor(), to.tile_floor())
    }

    pub(super) fn live_sidestep(&self, index: usize, fan: Fan, shared: bool) -> WorldPosition {
        let unit = &self.units[index].state;
        let neighbors = self.collisions.neighborhood(
            fan.from,
            unit.kind.is_naval(),
            self.tick.0.wrapping_add(u64::from(unit.id.0)),
        );
        let around = shared
            .then(|| self.bodies_around(index, fan.budget as i32, &neighbors))
            .flatten();
        fan.choose(|next| {
            self.config.valid_ground_position(next)
                && self.neighborhood_step_clear(index, fan.from, next, &neighbors, around.as_ref())
                && self.side_ground(index, fan.from, next)
        })
    }

    pub(in crate::game_world::movement_step) fn propose_sidestep(
        &self,
        index: usize,
        proposed: WorldPosition,
    ) -> Option<Box<Sidestep>> {
        let unit = &self.units[index].state;
        if unit.kind.is_naval() {
            return None;
        }
        let fan = self.step_fan(index, proposed)?;
        let neighbors = self.collisions.neighborhood(
            fan.from,
            false,
            self.tick.0.wrapping_add(u64::from(unit.id.0)),
        );
        let around = self.bodies_around(index, fan.budget as i32, &neighbors)?;
        let mut refused = Vec::new();
        let to = fan.choose(|next| {
            if !self.config.valid_ground_position(next) {
                return false;
            }
            let (dx, dy) = delta(next, fan.from);
            if let Some(body) = around.blocker(dx, dy, false) {
                if !refused.contains(&body) {
                    refused.push(body);
                }
                return false;
            }
            self.body_step_clear(unit.kind, fan.from, next)
                && self.side_ground(index, fan.from, next)
        });
        Some(Box::new(Sidestep { fan, refused, to }))
    }

    pub(super) fn use_sidestep(
        &self,
        index: usize,
        fan: Fan,
        plan: &Sidestep,
    ) -> Option<WorldPosition> {
        if plan.fan != fan
            || !self.contacts_hold(index, fan.budget as i32, &plan.refused)
            || (plan.to != fan.from
                && !self.collision_sweep(index, fan.from, plan.to, false, false))
        {
            return None;
        }
        #[cfg(test)]
        crate::game_world::route_scheduler::GroupWork::unmeasured(|| {
            assert_eq!(
                plan.to,
                self.live_sidestep(index, fan, false),
                "a worker missed an earlier heading or accepted a closed one"
            );
        });
        Some(plan.to)
    }
}
