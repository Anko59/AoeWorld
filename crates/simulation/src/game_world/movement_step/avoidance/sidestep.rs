//! How a blocked body steps aside. Workers look for the way from where all
//! stand before the tick's moves; the ordered pass takes it when the bodies it
//! was found among have not moved, and looks again when they have.
use super::super::collision::REFUSERS;
use super::*;
use aoe_core::EntityId;

/// The bodies that refused a step, the first few of them, and whether nothing
/// else did (`GameWorld::sweep_refusers`).
pub(in crate::game_world::movement_step) type Refused = ([Option<EntityId>; REFUSERS], bool);

/// What a worker found for a body whose step to `proposed` was refused.
#[derive(Clone, Copy, Debug)]
pub(in crate::game_world::movement_step) struct Sidestep {
    index: usize,
    from: WorldPosition,
    proposed: WorldPosition,
    /// `from` when no side is free, `proposed` when the way is open again.
    next: WorldPosition,
    /// The bodies that refused the step: their slots, and where they stood.
    refusers: [Option<(usize, EntityId, WorldPosition)>; REFUSERS],
    /// No other body refused it.
    all: bool,
}

impl Sidestep {
    /// The straight step was free, for bodies and ground both.
    pub(super) fn opens(&self) -> bool {
        self.next == self.proposed
    }

    pub(in crate::game_world::movement_step) fn stays(&self) -> bool {
        self.next == self.from
    }

    /// Only ground or buildings refuse the step: they do not change while
    /// bodies move.
    pub(super) fn walled(&self) -> bool {
        !self.opens() && self.all && self.refusers[0].is_none()
    }

    pub(super) fn from(&self) -> WorldPosition {
        self.from
    }

    /// Whether somebody is known to be in the way.
    pub(super) fn names_a_body(&self) -> bool {
        self.refusers[0].is_some()
    }

    pub(in crate::game_world::movement_step) fn matches(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
    ) -> bool {
        self.index == index && self.from == from && self.proposed == to
    }
}

impl GameWorld {
    pub(crate) fn avoid_unit_step(
        &mut self,
        index: usize,
        proposed: WorldPosition,
    ) -> WorldPosition {
        let from = self.units[index].state.position;
        if self.sidestep_ground(index, proposed)
            && self.local_unit_step_clear(index, from, proposed)
        {
            return proposed;
        }
        self.sidestep_now(index, proposed)
    }

    pub(super) fn sidestep_now(&mut self, index: usize, proposed: WorldPosition) -> WorldPosition {
        let next = self.find_sidestep(index, proposed);
        self.take_side(index, proposed, next);
        next
    }

    /// Whether terrain and buildings let the body make this step.
    fn sidestep_ground(&self, index: usize, proposed: WorldPosition) -> bool {
        let unit = &self.units[index].state;
        self.config.valid_ground_position(proposed)
            && self
                .unit_position_step_clear(unit.kind, unit.position, proposed)
                .unwrap_or(false)
            && self.building_step_clear(unit.position.tile_floor(), proposed.tile_floor())
    }

    /// The sidestep of a body whose step to `proposed` was `refused`. Changes
    /// nothing, so workers can look. One not `due` for a sidestep plans to stay.
    pub(in crate::game_world::movement_step) fn plan_sidestep(
        &self,
        index: usize,
        proposed: WorldPosition,
        due: bool,
        refused: Refused,
    ) -> Sidestep {
        let from = self.units[index].state.position;
        let next = if due {
            self.find_sidestep(index, proposed)
        } else {
            from
        };
        let (refusers, all) = match refused {
            // One remembered body suffices to hold a position. A step aside
            // holds only while everybody it was found among stands still.
            ([Some(_), None, ..], false) if next != from => {
                self.sweep_refusers(index, from, proposed)
            }
            known => known,
        };
        Sidestep {
            index,
            from,
            proposed,
            next,
            refusers: refusers.map(|id| {
                let id = id?;
                let at = self.collisions.unit_index(id);
                Some((at, id, self.units[at].state.position))
            }),
            all,
        }
    }

    /// The plan of a long blocked body whose straight step is free again.
    pub(in crate::game_world::movement_step) fn plan_open_step(
        &self,
        index: usize,
        proposed: WorldPosition,
    ) -> Sidestep {
        Sidestep {
            index,
            from: self.units[index].state.position,
            proposed,
            next: proposed,
            refusers: Default::default(),
            all: true,
        }
    }

    /// The plan for this very step of the mover whose turn it is.
    pub(super) fn planned_sidestep(
        &self,
        index: usize,
        proposed: WorldPosition,
    ) -> Option<Sidestep> {
        let from = self.units[index].state.position;
        self.mover_turn
            .blocked
            .as_ref()
            .map(Blocked::sidestep)
            .filter(|plan| plan.matches(index, from, proposed))
    }

    /// Whether the planned step is refused in the ordered pass: only what was
    /// written since the plan is asked when it knows everybody in the way.
    pub(super) fn step_still_refused(&self, index: usize, plan: &Sidestep) -> bool {
        let (kind, from, to) = (self.units[index].state.kind, plan.from, plan.proposed);
        if plan.opens() {
            return !self.proposed_sweep_holds(index, from, to);
        }
        if plan.walled()
            || self.still_in_the_way(plan)
            || self.collisions.quiet_since_proposals(
                from,
                to,
                kind.collision_radius(),
                kind.is_naval(),
            )
        {
            return true;
        }
        let clear = if plan.all {
            self.proposed_sweep_holds(index, from, to)
        } else {
            self.collision_sweep(index, from, to, false, false)
        };
        !clear || !self.body_step_clear(kind, from, to)
    }

    fn stands(&self, (at, id, stood): (usize, EntityId, WorldPosition)) -> bool {
        self.units.get(at).is_some_and(|other| {
            other.state.id == id && other.state.hp > 0 && other.state.position == stood
        })
    }

    /// Whether a body that refused the step when it was planned lives and has
    /// not moved since: then it refuses it still, whatever else moved.
    pub(super) fn still_in_the_way(&self, plan: &Sidestep) -> bool {
        plan.refusers
            .iter()
            .flatten()
            .any(|&body| self.stands(body))
    }

    pub(super) fn remember_blocker(&mut self, index: usize, plan: &Sidestep) {
        let by = plan.refusers[0].map(|(_, id, _)| id);
        if let Some(obstruction) = &mut self.units.unreported(index).obstruction {
            obstruction.by = by;
        }
    }

    /// Takes a planned sidestep, or the straight step when the way has opened.
    pub(in crate::game_world::movement_step) fn follow_sidestep(
        &mut self,
        index: usize,
        plan: &Sidestep,
    ) -> WorldPosition {
        self.remember_blocker(index, plan);
        if !self.step_still_refused(index, plan) && self.sidestep_ground(index, plan.proposed) {
            return plan.proposed;
        }
        self.step_aside(index, plan)
    }

    /// Terrain was checked by the plan; the bodies may have moved since.
    pub(super) fn step_aside(&mut self, index: usize, plan: &Sidestep) -> WorldPosition {
        if plan.stays() {
            return plan.from;
        }
        // The second of two bodies that meet answers the first one's actual
        // sidestep: both dodging by plan would meet again on the other side.
        let nobody_moved = plan
            .refusers
            .iter()
            .flatten()
            .all(|&body| self.stands(body));
        if !nobody_moved || !self.proposed_sweep_holds(index, plan.from, plan.next) {
            return self.sidestep_now(index, plan.proposed);
        }
        self.take_side(index, plan.proposed, plan.next);
        plan.next
    }

    /// A group member remembers the side it actually took, including fallback
    /// to the other side: it does not try to undo it next tick.
    fn take_side(&mut self, index: usize, proposed: WorldPosition, next: WorldPosition) {
        let from = self.units[index].state.position;
        if self.units[index].formation.is_none() || next == from {
            return;
        }
        let (dx, dy) = delta(proposed, from);
        let cross = dx * i64::from(next.y - from.y) - dy * i64::from(next.x - from.x);
        if cross != 0
            && let Some(obstruction) = &mut self.units[index].obstruction
        {
            obstruction.side = cross.signum() as i8;
        }
    }

    /// The first free place to the sides of a refused step, or where it stands.
    fn find_sidestep(&self, index: usize, proposed: WorldPosition) -> WorldPosition {
        let _span = self.fine_span("sidestep");
        let unit = self.units[index].state;
        let from = unit.position;
        if proposed == from {
            return from;
        }
        let (dx, dy) = delta(proposed, from);
        let budget = (dx * dx + dy * dy).isqrt();
        if let Some(next) = self.water_head_on_step(index, proposed) {
            return next;
        }
        // No relocation occurs until this decision returns. Reuse each cell's
        // cyclic sample across angles, never across another actor's step.
        let neighbors = self.collisions.neighborhood(
            from,
            unit.kind.is_naval(),
            self.tick.0.wrapping_add(u64::from(unit.id.0)),
        );
        let side = self.units[index].obstruction.map_or(1, |o| o.side) as i64;
        let yield_back = self.units[index]
            .obstruction
            .is_some_and(|o| o.blocked >= 32);
        // Traffic also needs the wider probes to leave fractional parking
        // wedges. Combat pursuits retain their established sidestep policy;
        // independent traffic still has no corridor-only lateral refinement.
        let wide_escape =
            yield_back && (self.units[index].formation.is_some() || unit.attack_target.is_none());
        let right = (-dy * side, dx * side);
        for (x, y) in [
            (dx + right.0, dy + right.1),
            right,
            (dx - right.0, dy - right.1),
            (-right.0, -right.1),
            if yield_back {
                (-dx + right.0, -dy + right.1)
            } else {
                (0, 0)
            },
            if wide_escape {
                (-dx + 2 * right.0, -dy + 2 * right.1)
            } else {
                (0, 0)
            },
            if wide_escape {
                (-dx - 2 * right.0, -dy - 2 * right.1)
            } else {
                (0, 0)
            },
            if yield_back { (-dx, -dy) } else { (0, 0) },
        ] {
            if x == 0 && y == 0 {
                continue;
            }
            let length = crate::game_path::segment_length(x, y) as i64;
            let next = WorldPosition::new(
                from.x + (x * budget / length) as i32,
                from.y + (y * budget / length) as i32,
            );
            if next != from
                && self.config.valid_ground_position(next)
                && self.neighborhood_step_clear(index, from, next, &neighbors)
                && self
                    .unit_position_step_clear(unit.kind, from, next)
                    .unwrap_or(false)
                && self.building_step_clear(from.tile_floor(), next.tile_floor())
            {
                return next;
            }
        }
        from
    }
}
