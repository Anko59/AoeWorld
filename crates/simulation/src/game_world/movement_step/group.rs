//! Group proposals share the immutable parallel batch and ordered index/vision
//! writes with ordinary movers. Body collision revalidation stays until PR 7.
use super::*;
use crate::UnitKind;
use crate::game_world::formation::{Motion, group_step};

impl GameWorld {
    fn group_tile_sealed(&self, kind: UnitKind, from: WorldPosition, tables: &Tables) -> bool {
        // A body on or beside a diagonal deck can stand over a water corner
        // whose tile has no grid exit; the continuous deck still carries it.
        if self.near_deck(from) {
            return false;
        }
        tables.group_cell_sealed(self, kind, from.tile_floor())
    }

    pub(super) fn uncached_group_cell_sealed(
        &self,
        kind: UnitKind,
        tile: aoe_core::TileCoord,
    ) -> bool {
        (-1..=1).all(|dy| {
            (-1..=1).all(|dx| {
                if dx == 0 && dy == 0 {
                    return true;
                }
                self.group_work.collision(1);
                let to = aoe_core::TileCoord::new(tile.x + dx, tile.y + dy);
                !self.unit_step_clear(kind, tile, to).unwrap_or(false)
                    || !self.building_step_clear(tile, to)
            })
        })
    }

    fn group_static_step_clear(
        &self,
        kind: UnitKind,
        from: WorldPosition,
        to: WorldPosition,
        certified: bool,
    ) -> bool {
        if self.deck_recovery_step(kind, from, to) {
            return true;
        }
        if certified {
            // Clearance proves tile bodies/buildings, but not elevation edges.
            return from.tile_floor() == to.tile_floor()
                || self
                    .unit_position_step_clear(kind, from, to)
                    .unwrap_or(false);
        }
        self.body_step_clear(kind, from, to)
            && self
                .unit_position_step_clear(kind, from, to)
                .unwrap_or(false)
            && self.building_step_clear(from.tile_floor(), to.tile_floor())
    }

    fn group_sweep_clear(
        &self,
        index: usize,
        from: WorldPosition,
        to: WorldPosition,
        maximum_radius: i32,
        padding: i32,
    ) -> bool {
        let _span = self.fine_span("avoidance_query");
        self.collision_sweep_bounded(
            index,
            from,
            to,
            false,
            false,
            Some((maximum_radius, padding)),
        )
    }

    pub(super) fn propose_group_step(&self, index: usize, tables: &Tables) -> Option<FastStep> {
        let mut motion = self.formation_motion(index)?;
        self.group_work.members(1);
        let stored = &self.units[index];
        let mut state = stored.state;
        let from = state.position;
        // An isolated tile has no exit, so do not creep toward its edge or
        // spend a detached route search. Keep the independent arrival wait.
        if !motion.static_clear && self.group_tile_sealed(state.kind, from, tables) {
            motion.target = from;
            motion.center = from;
        }
        motion.neighbor_radius = tables.neighbor_radius[usize::from(state.kind.is_naval())];
        let mut refused = None;
        let mut position = if motion.done {
            from
        } else {
            group_step(from, motion.target, motion.budget)
        };
        let primary_static =
            self.group_static_step_clear(state.kind, from, position, motion.static_clear);
        if !primary_static {
            motion.obstructed = true;
            position = group_step(from, motion.center, motion.budget);
        }
        // An unseen bystander's squad moves as one body: terrain and
        // buildings stop it (checked above), other bodies do not.
        motion.unseen = primary_static && self.unseen_bystander(index);
        // Static terrain/buildings do not mutate during the movement phase.
        // The primary sweep already checked the body; only a fallback needs it.
        if motion.unseen {
            motion.certified = true;
        } else if !primary_static
            && !self.group_static_step_clear(state.kind, from, position, false)
        {
            // The fallback towards the slot centre was never proven: check
            // its tile, body footprint and buildings like any other step, or
            // a squeezed member is pushed onto ground it cannot walk.
            position = from;
        } else if let Some(id) = self.known_blocker(index, from, position) {
            refused = Some(([Some(id), None, None], false));
            position = from;
        } else {
            // Overflow samples only 32 bodies. Even if an earlier ordered
            // step later removes the overflow, that snapshot proves nothing
            // about the omitted bodies: retain the ordinary ordered recheck.
            motion.certified = !self.collisions.overfull_near(from, position)
                && self.group_sweep_clear(
                    index,
                    from,
                    position,
                    motion.neighbor_radius,
                    tables.group_step_bound,
                );
            if !motion.certified {
                let answer = self.sweep_refusers(index, from, position);
                if !matches!(answer, ([None, ..], true)) {
                    refused = Some(answer);
                    position = from;
                }
            }
        }
        let held = position == from && !motion.done && !motion.unseen && from != motion.target;
        let blocked = held.then(|| {
            // As for a lone blocked soldier. A body stopped just now and a ship
            // look at once for another heading.
            let due = state.previous_position != from
                || state.kind.is_naval()
                || stored
                    .obstruction
                    .is_some_and(|o| o.last_tick.wrapping_add(1) != self.tick.0)
                || self.sidestep_due(index);
            let towards = if primary_static {
                motion.target
            } else {
                motion.center
            };
            let proposed = group_step(from, towards, motion.budget);
            let refused = refused.unwrap_or_else(|| self.sweep_refusers(index, from, proposed));
            Blocked::stepping(self.plan_sidestep(index, proposed, due, refused))
        });
        motion = motion.at(position);
        group_state(&mut state, motion, position);
        Some(FastStep {
            index,
            vision_stale: self.unit_vision_stale(&state, tables.economy(self, state.player)),
            bucket: ChunkCoord::from_position(position),
            state,
            order: stored.order,
            pops: 0,
            keeps_moving: false,
            member: Some(motion),
            blocked,
        })
    }

    /// Whether a member's step is still free now that others have moved.
    fn group_step_holds(
        &self,
        index: usize,
        from: WorldPosition,
        step: &FastStep,
        motion: Motion,
    ) -> bool {
        let to = step.state.position;
        if motion.certified && !self.collisions.overfull_near(from, to) {
            return true;
        }
        if from == step.state.previous_position {
            self.proposed_sweep_holds(index, from, to)
        } else {
            self.group_sweep_clear(index, from, to, motion.neighbor_radius, 0)
        }
    }

    pub(super) fn adjust_group_step(&mut self, step: &mut FastStep, motion: Motion) {
        let index = step.index;
        self.group_work.members(1);
        let from = self.units[index].state.position;
        if !motion.done
            && !motion.unseen
            && ((step.state.position == from && from != motion.target)
                || !self.group_step_holds(index, from, step, motion))
        {
            let turns = self.obstruction_turns(index);
            self.record_obstruction_towards(index, motion.target);
            let mut proposed = group_step(from, motion.target, motion.budget);
            // Terrain cannot mutate during ordered movement. While the actor
            // still starts at its snapshot point, the proposal tested this
            // very primary step: reuse its verdict, refusal included (a
            // blocked member re-ran it every tick, #978). Body traffic is the
            // part that earlier writes can invalidate.
            let same_start = from == step.state.previous_position;
            let terrain_clear = if same_start {
                !motion.obstructed
            } else {
                self.group_static_step_clear(step.state.kind, from, proposed, false)
            };

            if !terrain_clear {
                proposed = group_step(from, motion.center, motion.budget);
            }
            // An unseen bystander's squad moves as one body even round terrain:
            // other bodies never stop it, so it needs no sidestep, only ground.
            let position = if self.unseen_bystander(index) {
                if terrain_clear
                    || self.group_static_step_clear(step.state.kind, from, proposed, false)
                {
                    proposed
                } else {
                    from
                }
            } else if let Some(plan) = step
                .blocked
                .as_ref()
                .map(Blocked::sidestep)
                .filter(|plan| !turns && plan.matches(index, from, proposed))
            {
                self.follow_sidestep(index, &plan)
            } else {
                self.avoid_unit_step(index, proposed)
            };
            step.member = Some(
                Motion {
                    obstructed: motion.obstructed || !terrain_clear,
                    ..motion
                }
                .at(position),
            );
            step.state = self.units[index].state;
            group_state(&mut step.state, motion, position);
            step.bucket = ChunkCoord::from_position(position);
            step.vision_stale =
                self.unit_vision_stale(&step.state, self.player_economy(step.state.player));
        }
    }
}

fn group_state(state: &mut GameUnit, motion: Motion, position: WorldPosition) {
    let previous = state.position;
    state.previous_position = previous;
    state.position = position;
    // Queued waypoints are passing points. Final slots arrive independently,
    // including before the virtual anchor, so their members can fight at once.
    let arrived = motion.final_leg && (motion.done || position == motion.goal);
    state.moving = !arrived;
    state.task = if arrived {
        UnitTask::Idle
    } else {
        UnitTask::Moving
    };
    state.facing = if arrived {
        motion.facing
    } else {
        facing_for(
            i64::from(position.x - previous.x),
            i64::from(position.y - previous.y),
            motion.facing,
        )
    };
}
